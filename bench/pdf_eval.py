#!/usr/bin/env python3
"""Check elpdf on real PDFs.

    python3 -m venv bench/.venv
    bench/.venv/bin/pip install python-docx pillow pypdf pdfplumber pymupdf
    ELPDF_PDFIUM=/path/to/libpdfium.dylib bench/.venv/bin/python bench/pdf_eval.py

Sample documents are written with python-docx and turned into PDFs by LibreOffice,
which must be installed. For each PDF the script checks that elpdf's Markdown holds
the expected content in the expected form: headings, paragraphs joined across line
and page breaks, nested lists, tables, columns in reading order, no page numbers or
running headers, and a flag on scanned pages.

It then compares elpdf with pypdf, pdfplumber and PyMuPDF on the checks that apply to
plain text, and on speed: each reads the text of a long report. elpdf is timed through
its command, so its times include starting the program and loading PDFium.
"""

import json
import re
import time
import shutil
import subprocess
import sys
from pathlib import Path

import docx
from docx.enum.section import WD_SECTION
from docx.oxml.ns import qn
from docx.oxml import OxmlElement
from docx.shared import Pt, Inches
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "bench" / "data" / "pdf"
ELPDF = ROOT / "target" / "release" / "elpdf"
SOFFICE = shutil.which("soffice") or "/Applications/LibreOffice.app/Contents/MacOS/soffice"

LONG = (
    "Rivers in the valley carry water from the glaciers to the fields below, and the "
    "farmers who depend on them have watched the flow change over the last twenty years. "
)


def page_numbers(section):
    """Adds "Page N" to the footer and a running header."""
    section.header.paragraphs[0].text = "Water Survey 2026"
    p = section.footer.paragraphs[0]
    p.add_run("Page ")
    run = p.add_run()
    for kind, text in (("begin", None), (None, "PAGE"), ("end", None)):
        if kind:
            el = OxmlElement("w:fldChar")
            el.set(qn("w:fldCharType"), kind)
        else:
            el = OxmlElement("w:instrText")
            el.text = text
        run._r.append(el)


def build_report(path):
    d = docx.Document()
    d.core_properties.title = "Water Survey"
    d.core_properties.author = "Asha Rao"
    page_numbers(d.sections[0])
    d.add_heading("Water Survey", level=0)
    d.add_heading("Introduction", level=1)
    d.add_paragraph(LONG * 3)
    p = d.add_paragraph("Readings were taken at ")
    p.add_run("twelve stations").bold = True
    p.add_run(" along the river.")
    d.add_heading("Method", level=2)
    for text in ("Collect samples", "Measure flow"):
        d.add_paragraph(text, style="List Bullet")
    d.add_paragraph("At the surface", style="List Bullet 2")
    d.add_paragraph("At the bed", style="List Bullet 2")
    d.add_paragraph("Record the date", style="List Bullet")
    for text in ("Label each bottle", "Send to the lab"):
        d.add_paragraph(text, style="List Number")
    d.add_heading("Results", level=1)
    t = d.add_table(rows=4, cols=3)
    t.style = "Table Grid"
    for r, row in enumerate([("Station", "Flow", "Clarity"), ("Upper", "12.5", "Clear"),
                             ("Middle", "9.8", "Cloudy"), ("Lower", "7.1", "Muddy")]):
        for c, text in enumerate(row):
            t.cell(r, c).text = text
    d.add_paragraph("The flow falls steadily from the upper station to the lower one.")
    d.add_heading("Discussion", level=1)
    for _ in range(8):
        d.add_paragraph(LONG * 4)
    d.add_paragraph("The last paragraph of the report ends here.")
    d.save(path)


def build_columns(path):
    d = docx.Document()
    d.add_heading("Newsletter", level=1)
    d.add_paragraph("A short note across the full width of the page, above the columns.")
    section = d.add_section(WD_SECTION.CONTINUOUS)
    cols = section._sectPr.xpath("./w:cols")
    el = cols[0] if cols else OxmlElement("w:cols")
    el.set(qn("w:num"), "2")
    el.set(qn("w:space"), "720")
    if not cols:
        section._sectPr.append(el)
    d.add_paragraph("FIRSTCOLUMN starts the story. " + LONG * 4)
    d.add_paragraph("MIDDLE of the story continues. " + LONG * 4)
    d.add_paragraph("LASTWORDS end the story. " + LONG * 2)
    d.save(path)


def build_scan(path, png):
    img = Image.new("RGB", (1240, 1754), "white")
    draw = ImageDraw.Draw(img)
    for i in range(30):
        draw.rectangle((100, 100 + i * 50, 1100, 120 + i * 50), fill="black")
    img.save(png)
    d = docx.Document()
    d.add_picture(str(png), width=Inches(6.2))
    d.save(path)


def build_long(path, copies=40):
    """The report, many times over: about 55 pages."""
    d = docx.Document()
    page_numbers(d.sections[0])
    for n in range(copies):
        d.add_heading(f"Part {n + 1}", level=1)
        d.add_paragraph(LONG * 3)
        for text in ("Collect samples", "Measure flow", "Record the date"):
            d.add_paragraph(text, style="List Bullet")
        t = d.add_table(rows=4, cols=3)
        for r in range(4):
            for c in range(3):
                t.cell(r, c).text = f"{r}.{c}"
        for _ in range(6):
            d.add_paragraph(LONG * 3)
    d.save(path)


def to_pdf(src):
    subprocess.run([SOFFICE, "--headless", "--convert-to", "pdf", "--outdir", str(OUT), str(src)],
                   check=True, capture_output=True)
    return src.with_suffix(".pdf")


def elpdf(path, *args):
    out = subprocess.run([str(ELPDF), *args, str(path)], capture_output=True, text=True)
    if out.returncode != 0:
        raise SystemExit(f"elpdf failed on {path}: {out.stderr}")
    return out.stdout


def before(md, a, b):
    return a in md and b in md and md.index(a) < md.index(b)


def other_readers():
    import pdfplumber
    import pymupdf
    import pypdf

    def with_pypdf(path):
        return "\n".join(p.extract_text() or "" for p in pypdf.PdfReader(path).pages)

    def with_pdfplumber(path):
        with pdfplumber.open(path) as pdf:
            return "\n".join(p.extract_text() or "" for p in pdf.pages)

    def with_pymupdf(path):
        with pymupdf.open(path) as pdf:
            return "\n".join(p.get_text() for p in pdf)

    return {
        f"pypdf {pypdf.__version__}": with_pypdf,
        f"pdfplumber {pdfplumber.__version__}": with_pdfplumber,
        f"PyMuPDF {pymupdf.__version__}": with_pymupdf,
    }


def text_checks(report_text, columns_text):
    flat = " ".join(report_text.split())
    cols = " ".join(columns_text.split())
    return {
        "columns in reading order": before(cols, "FIRSTCOLUMN", "MIDDLE") and before(cols, "MIDDLE", "LASTWORDS"),
        "no running header": "Water Survey 2026" not in report_text,
        "no page numbers": not re.search(r"^\s*Page \d+\s*$", report_text, re.M),
        "ligatures whole (Newsletter)": "Newsletter" in cols,
        "table row together": bool(re.search(r"Middle\W+9\.8\W+Cloudy", flat)),
        "paragraph not split": (LONG * 3).strip() in flat,
    }


def compare(report, columns, long_pdf):
    readers = {"elpdf": lambda p: elpdf(p, "--format", "text")}
    readers.update(other_readers())
    results = {name: text_checks(read(report), read(columns)) for name, read in readers.items()}
    names = list(results)
    print("\n| Check | " + " | ".join(names) + " |")
    print("|---|" + "---|" * len(names))
    for check in next(iter(results.values())):
        marks = ["yes" if results[n][check] else "no" for n in names]
        print(f"| {check} | " + " | ".join(marks) + " |")

    print(f"\nSpeed on {long_pdf.name} (best of 3):\n")
    print("| Reader | Time | Characters |\n|---|---|---|")
    for name, read in readers.items():
        best, text = None, ""
        for _ in range(3):
            start = time.perf_counter()
            text = read(long_pdf)
            took = time.perf_counter() - start
            best = took if best is None else min(best, took)
        print(f"| {name} | {best * 1000:.0f} ms | {len(text):,} |")


def main():
    if not ELPDF.exists():
        raise SystemExit("build first: cargo build --release -p elpdf")
    if not Path(SOFFICE).exists():
        raise SystemExit("LibreOffice is needed to make the sample PDFs")
    OUT.mkdir(parents=True, exist_ok=True)

    report = OUT / "report.docx"
    columns = OUT / "columns.docx"
    scan = OUT / "scan.docx"
    build_report(report)
    build_columns(columns)
    build_scan(scan, OUT / "scan.png")
    long_doc = OUT / "long.docx"
    build_long(long_doc)
    report, columns, scan = to_pdf(report), to_pdf(columns), to_pdf(scan)
    long_pdf = to_pdf(long_doc)

    md = elpdf(report)
    meta = json.loads(elpdf(report, "--format", "json"))
    cols = elpdf(columns)
    scan_json = json.loads(elpdf(scan, "--format", "json"))
    pages = {b.get("origin", {}).get("page") for b in meta["blocks"]}

    checks = [
        ("report", "title from the file", meta["meta"].get("title") == "Water Survey"),
        ("report", "author", meta["meta"].get("author") == "Asha Rao"),
        ("report", "title heading", re.search(r"^# Water Survey$", md, re.M)),
        ("report", "section heading", re.search(r"^## Introduction$", md, re.M)),
        ("report", "subsection below section", re.search(r"^###+ Method$", md, re.M)),
        ("report", "wrapped paragraph joined", (LONG * 3).strip() in md),
        ("report", "bold kept inline", "Readings were taken at **twelve stations** along the river." in md),
        ("report", "bullet item", re.search(r"^- Collect samples$", md, re.M)),
        ("report", "nested bullet", re.search(r"^  +- At the surface$", md, re.M)),
        ("report", "back to top level", re.search(r"^- Record the date$", md, re.M)),
        ("report", "numbered list", re.search(r"^1\. Label each bottle$", md, re.M)),
        ("report", "table header", re.search(r"^\| Station \| Flow \| Clarity \|$", md, re.M)),
        ("report", "table row", re.search(r"^\| Middle \| 9\.8 \| Cloudy \|$", md, re.M)),
        ("report", "no page numbers", not re.search(r"^Page \d+$", md, re.M)),
        ("report", "no running header", "Water Survey 2026" not in md),
        ("report", "several pages, origins kept", len(pages) >= 2 and None not in pages),
        ("report", "last paragraph", "The last paragraph of the report ends here." in md),
        ("columns", "heading first", cols.startswith("# Newsletter")),
        ("columns", "full-width text before columns", before(cols, "above the columns", "FIRSTCOLUMN")),
        ("columns", "left column before right", before(cols, "FIRSTCOLUMN", "MIDDLE") and before(cols, "MIDDLE", "LASTWORDS")),
        ("scan", "scanned page flagged", any(f.get("type") == "scanned" for b in scan_json["blocks"] for f in b.get("flags", []))),
    ]
    failed = 0
    for doc, name, ok in checks:
        failed += not ok
        print(f"{'ok  ' if ok else 'FAIL'} {doc:8} {name}")
    print(f"\n{len(checks) - failed}/{len(checks)} checks pass")
    if failed:
        print("\n--- report.pdf ---\n" + md + "\n--- columns.pdf ---\n" + cols)
        sys.exit(1)
    if "--no-compare" not in sys.argv:
        compare(report, columns, long_pdf)


if __name__ == "__main__":
    main()
