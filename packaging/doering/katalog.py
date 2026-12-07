#!/usr/bin/env python3
"""DoeringCraft: setzt packaging/doering/de.tsv in den deutschen Katalog des Originals ein.

Aufruf: katalog.py <craft-i18n-Ordner>

Eine Zeile aus de.tsv ersetzt die Zeile mit gleichem Kontext und gleichem englischem Text in
locales/de/pdfcraft.tsv; alle anderen werden angehängt. Bricht ab, wenn eine Zeile nicht drei
Spalten hat oder die Platzhalter ({name}) in beiden Texten nicht übereinstimmen.
"""
import os
import re
import sys

TAB = chr(9)
NL = chr(10)


def zeilen(pfad):
    with open(pfad, encoding="utf-8") as f:
        return f.read().split(NL)


def main():
    if len(sys.argv) != 2:
        sys.exit("Aufruf: katalog.py <craft-i18n-Ordner>")
    ziel = os.path.join(sys.argv[1], "locales", "de", "pdfcraft.tsv")
    eigene = os.path.join(os.path.dirname(os.path.abspath(__file__)), "de.tsv")
    neu = {}
    for nr, zeile in enumerate(zeilen(eigene), 1):
        if not zeile.strip() or zeile.startswith("#"):
            continue
        teile = zeile.split(TAB)
        if len(teile) != 3 or not teile[1] or not teile[2]:
            sys.exit(f"de.tsv Zeile {nr}: drei Spalten erwartet")
        if teile[0] != "@id" and sorted(re.findall(r"\{\w+\}", teile[1])) != sorted(re.findall(r"\{\w+\}", teile[2])):
            sys.exit(f"de.tsv Zeile {nr}: Platzhalter stimmen nicht überein")
        neu[(teile[0], teile[1])] = zeile
    ersetzt = 0
    aus = []
    for zeile in zeilen(ziel):
        teile = zeile.split(TAB)
        if not zeile.startswith("#") and len(teile) >= 3 and (teile[0], teile[1]) in neu:
            ersetzt += 1
            continue
        aus.append(zeile)
    while aus and not aus[-1].strip():
        aus.pop()
    aus.extend(neu.values())
    with open(ziel, "w", encoding="utf-8", newline=NL) as f:
        f.write(NL.join(aus) + NL)
    print(f"katalog.py: {len(neu)} Zeilen eingesetzt, davon {ersetzt} ersetzt ({ziel})")


if __name__ == "__main__":
    main()
