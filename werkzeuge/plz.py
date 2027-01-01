"""Baut crates/connectors/daten/orte.tsv.gz aus den Postleitzahlen von GeoNames.

Quelle: https://download.geonames.org/export/zip/ (CC BY 4.0), gleiche Dateien auch unter
https://github.com/symerio/postal-codes-data. Aufruf: python3 werkzeuge/plz.py <Ordner mit DE.txt, AT.txt, ...>

Spalten: Land, Postleitzahl, Ort, Kreis oder Gemeinde, Region, Breite, Laenge. Die
Koordinaten sind auf 0,1 Grad gerundet, genauer braucht sie das Wetter nicht.
"""
import gzip
import re
import sys
from pathlib import Path

ZIEL = Path(__file__).parent.parent / "crates/connectors/daten/orte.tsv.gz"


def main(ordner):
    zeilen = set()
    for land in ["DE", "AT", "CH", "LI", "LU"]:
        for z in (Path(ordner) / f"{land}.txt").read_text(encoding="utf-8").splitlines():
            f = z.split("\t")
            ort, region = f[2].strip(), re.sub(r"^(Kanton|Canton de|Canton du|Canton of) ", "", f[3]).replace("Berne", "Bern")
            # Postfachnummern wie "Bern 16" sind keine Orte.
            if land == "CH" and re.search(r" \d+$", ort):
                continue
            kreis = (f[7] or f[5]).strip()
            if land in ("LI", "LU"):
                kreis, region = ("" if land == "LI" else kreis), ""
            zeilen.add((land, f[1].removeprefix("L-"), ort, "" if kreis == ort and land != "DE" else kreis, region, f"{float(f[9]):.1f}", f"{float(f[10]):.1f}"))
    ZIEL.parent.mkdir(exist_ok=True)
    ZIEL.write_bytes(gzip.compress("\n".join("\t".join(z) for z in sorted(zeilen)).encode(), 9, mtime=0))
    print(len(zeilen), "Orte,", ZIEL.stat().st_size, "Byte")


main(sys.argv[1])
