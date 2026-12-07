#!/usr/bin/env python3
"""DoeringCraft: packt die große WebAssembly-Datei der Web-Fassung und lässt die Seite sie entpacken.

Aufruf: web-packen.py <dist/web>

GitHub nimmt keine Datei über 100 MB an, die WebAssembly-Datei hat über 110 MB. Sie wird deshalb
gzip-gepackt als <name>_bg.wgz abgelegt; index.html lädt sie und entpackt sie im Browser
(DecompressionStream). Die Endung .wgz kennt kein Webserver, er liefert die Datei also unverändert aus.
Der OCR-Worker ist klein und bleibt, wie er ist.
"""
import gzip
import os
import re
import shutil
import sys

NL = chr(10)


def main():
    if len(sys.argv) != 2:
        sys.exit("Aufruf: web-packen.py <dist/web>")
    ordner = sys.argv[1]
    seite = os.path.join(ordner, "index.html")
    with open(seite, encoding="utf-8") as f:
        html = f.read()
    treffer = re.findall(r"const wasm = await init\(\{ module_or_path: '\./(pdfcraft-web-[0-9a-f]+_bg)\.wasm' \}\);", html)
    if len(treffer) != 1:
        sys.exit("web-packen.py: Aufruf von init() in index.html nicht gefunden; Trunk schreibt ihn anders als erwartet")
    name = treffer[0]
    quelle = os.path.join(ordner, name + ".wasm")
    ziel = os.path.join(ordner, name + ".wgz")
    with open(quelle, "rb") as ein, gzip.GzipFile(ziel, "wb", compresslevel=9, mtime=0) as aus:
        shutil.copyfileobj(ein, aus, 1 << 20)
    os.remove(quelle)
    alt = "const wasm = await init({ module_or_path: './" + name + ".wasm' });"
    neu = NL.join([
        "// DoeringCraft: Die WebAssembly-Datei liegt gzip-gepackt daneben (packaging/doering/web-packen.py).",
        "const gepackt = await fetch('./" + name + ".wgz');",
        "if (!gepackt.ok) throw new Error('WebAssembly-Datei nicht geladen: HTTP ' + gepackt.status);",
        "const wasm = await init({ module_or_path: new Response(gepackt.body.pipeThrough(new DecompressionStream('gzip')), { headers: { 'Content-Type': 'application/wasm' } }) });",
    ])
    html = html.replace(alt, neu)
    html, n = re.subn(r'<link rel="preload" href="\./' + re.escape(name) + r'\.wasm"[^>]*>', "", html)
    if n != 1:
        sys.exit("web-packen.py: Vorlade-Verweis auf die WebAssembly-Datei nicht gefunden")
    with open(seite, "w", encoding="utf-8", newline=NL) as f:
        f.write(html)
    print(f"web-packen.py: {name}.wgz {os.path.getsize(ziel)} Bytes")


if __name__ == "__main__":
    main()
