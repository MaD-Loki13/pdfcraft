/// Told every frame whether any tab has unsaved work, or an OCR review is not yet accepted or
/// rejected, so a host page can warn before leaving.
pub type HostDirtyFn = Box<dyn FnMut(bool)>;

/// Delivers a saved document to an embedding web page: name, bytes, and whether Save As was requested.
pub type HostSaveFn = Box<dyn Fn(&str, &[u8], bool) -> Result<(), String>>;

/// DoeringCraft: what the embedding page asks of the app (`pdfcraft:insert-text`, `pdfcraft:fill-fields`).
pub enum HostRequest {
    /// Text the next click on a page places, as Fill & Sign's date is placed.
    InsertText(String),
    /// Values for the form's empty text fields, by field name.
    FillFields(Vec<(String, String)>),
    /// What the active document says, page by page (`pdfcraft:text-request`), for the host's spelling check.
    Text,
}

/// DoeringCraft: what the app tells the embedding page.
pub enum HostReport {
    /// The viewed page (from 0) and the number of pages of the active document.
    Page { page: usize, pages: usize },
    /// How many fields a [`HostRequest::FillFields`] filled in.
    Filled(usize),
    /// Each page's text: its own lines, then what was typed onto it (comments, filled-in text
    /// fields). `more` when the document has pages past the last one given.
    Text { pages: Vec<String>, more: bool },
}

/// DoeringCraft: delivers a [`HostReport`] to the embedding web page.
pub type HostReportFn = Box<dyn Fn(HostReport)>;

/// The requests of the embedding page, filled by its message listener and emptied every frame.
pub type HostRequests = std::sync::Arc<std::sync::Mutex<Vec<HostRequest>>>;

/// `text` as XML character data or an attribute value; characters XML 1.0 has no place for are left out.
fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' | '\t' => out.push(c),
            c if c < ' ' => {}
            c => out.push(c),
        }
    }
    out
}

impl crate::PdfCraftApp {
    /// DoeringCraft: act on what the embedding page asked for, and tell it the page in view.
    pub(crate) fn host_tick(&mut self, ctx: &egui::Context) {
        let requests = match self.host_requests.as_ref().map(|slot| slot.lock()) {
            Some(Ok(mut slot)) => std::mem::take(&mut *slot),
            _ => Vec::new(),
        };
        for request in requests {
            match request {
                HostRequest::InsertText(text) => self.host_insert_text(ctx, &text),
                HostRequest::FillFields(values) => self.host_fill_fields(ctx, &values),
                HostRequest::Text => self.host_send_text(),
            }
        }
        // The text waits only while the tool that places it is the one in hand.
        if self.host_text.is_some() && self.quick_tool != crate::QuickTool::Fill(crate::fill_sign::FillTool::Date) {
            self.host_text = None;
        }
        let now = self.active_ids().and_then(|(i, _)| self.views.get(i)).map(|view| (view.view.current, view.page_count()));
        if now != self.host_page_sent {
            self.host_page_sent = now;
            if let (Some(report), Some((page, pages))) = (self.host_report.as_ref(), now) {
                report(HostReport::Page { page, pages });
            }
        }
    }

    /// The next click on a page places `text`; then the tool in hand before comes back.
    fn host_insert_text(&mut self, ctx: &egui::Context, text: &str) {
        let text = text.trim();
        if text.is_empty() || self.active_ids().is_none() {
            return;
        }
        let back = match self.host_text.take() {
            Some((_, tool, fill)) => (tool, fill),
            None => (self.quick_tool, self.fill_tool),
        };
        self.execute(ctx, "sign.fill.date");
        if self.quick_tool == crate::QuickTool::Fill(crate::fill_sign::FillTool::Date) {
            self.host_text = Some((text.to_string(), back.0, back.1));
        }
    }

    /// Tell the host what the active document says: at most 300 pages and two million bytes of text.
    fn host_send_text(&mut self) {
        const PAGES: usize = 300;
        const BYTES: usize = 2_000_000;
        let mut pages: Vec<String> = Vec::new();
        let mut more = false;
        if let Some(doc) = self.active_ids().and_then(|(_, id)| self.session.get(id)) {
            let count = doc.info.pages.len();
            let mut left = BYTES;
            for page in 0..count.min(PAGES) {
                let mut text = String::new();
                for line in doc.text_lines(page) {
                    text.push_str(&line.text);
                    text.push('\n');
                }
                for annotation in doc.info.annotations.iter().filter(|a| a.page == page) {
                    if let Some(contents) = annotation.contents.as_deref() {
                        text.push_str(contents);
                        text.push('\n');
                    }
                }
                for field in doc.form.iter() {
                    if matches!(field.kind, pdfcraft_engine::FormFieldKind::Text) && field.widgets.first().and_then(|w| w.page) == Some(page) {
                        for value in field.value.iter() {
                            text.push_str(value);
                            text.push('\n');
                        }
                    }
                }
                if text.len() > left {
                    more = true;
                    break;
                }
                left -= text.len();
                pages.push(text);
            }
            if count > PAGES {
                more = true;
            }
        }
        if let Some(report) = self.host_report.as_ref() {
            report(HostReport::Text { pages, more });
        }
    }

    /// Fill the form's empty text fields from `values` (field name, value), names matched without
    /// regard to case. What is already filled in stays as it is.
    fn host_fill_fields(&mut self, ctx: &egui::Context, values: &[(String, String)]) {
        let mut xfdf = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><xfdf xmlns=\"http://ns.adobe.com/xfdf/\" xml:space=\"preserve\"><fields>");
        let mut count = 0usize;
        if let Some(doc) = self.active_ids().and_then(|(_, id)| self.session.get(id)) {
            for field in doc.form.iter() {
                // A name with a period is a field below another: XFDF nests those, and the templates this is for have none.
                if !matches!(field.kind, pdfcraft_engine::FormFieldKind::Text) || field.name.contains('.') || field.value.iter().any(|v| !v.is_empty()) {
                    continue;
                }
                let Some((_, value)) = values.iter().find(|(name, value)| !value.is_empty() && name.eq_ignore_ascii_case(&field.name)) else { continue };
                xfdf.push_str("<field name=\"");
                xfdf.push_str(&xml_escape(&field.name));
                xfdf.push_str("\"><value>");
                xfdf.push_str(&xml_escape(value));
                xfdf.push_str("</value></field>");
                count += 1;
            }
        }
        xfdf.push_str("</fields></xfdf>");
        let filled = count > 0 && self.apply_edit(ctx, pdfcraft_engine::Edit::ImportData { name: "Auftragsdaten.xfdf".into(), bytes: std::sync::Arc::new(xfdf.into_bytes()) });
        if let Some(report) = self.host_report.as_ref() {
            report(HostReport::Filled(if filled { count } else { 0 }));
        }
    }
}
