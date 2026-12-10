#!/usr/bin/env python3
"""Check eloffice on real Office files and compare its speed with the Python libraries.

    python3 -m venv bench/.venv
    bench/.venv/bin/pip install python-docx openpyxl python-pptx
    bench/.venv/bin/python bench/office_eval.py

Sample files are written with python-docx, openpyxl and python-pptx, and saved a second
time by LibreOffice when it is installed, so the files come from two different writers.
For each file the script checks that eloffice's Markdown holds the expected content in
the expected form (headings, list items, table rows, slide notes).

Speed: each library reads the text of a large document, workbook and presentation.
eloffice is timed through its command, so its times include starting the program.
"""

import datetime
import shutil
import subprocess
import sys
import time
from pathlib import Path

import docx
import openpyxl
import pptx
from docx.enum.text import WD_BREAK
from pptx.util import Inches

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "bench" / "data" / "office"
ELOFFICE = ROOT / "target" / "release" / "eloffice"
SOFFICE = shutil.which("soffice") or "/Applications/LibreOffice.app/Contents/MacOS/soffice"


def build_docx(path):
    d = docx.Document()
    d.core_properties.title = "Field guide"
    d.core_properties.author = "Asha Rao"
    d.add_heading("Field guide", level=0)
    d.add_heading("Getting started", level=1)
    p = d.add_paragraph("Install the tool, then run it with ")
    p.add_run("care").bold = True
    p.add_run(" and ")
    p.add_run("patience").italic = True
    p.add_run(".")
    d.add_paragraph("First bullet", style="List Bullet")
    d.add_paragraph("Second bullet", style="List Bullet")
    d.add_paragraph("Nested bullet", style="List Bullet 2")
    d.add_paragraph("Step one", style="List Number")
    d.add_paragraph("Step two", style="List Number")
    d.add_heading("Results", level=2)
    t = d.add_table(rows=3, cols=3)
    for r, row in enumerate([["Region", "Q1", "Q2"], ["North", "10", "12"], ["South", "7", "9"]]):
        for c, value in enumerate(row):
            t.cell(r, c).text = value
    d.add_paragraph("A closing quote.", style="Quote")
    p = d.add_paragraph("Line one")
    p.add_run().add_break(WD_BREAK.LINE)
    p.add_run("Line two")
    d.save(path)
    return [
        "# Field guide",
        "# Getting started",
        "Install the tool, then run it with **care** and *patience*.",
        "- First bullet\n- Second bullet\n  - Nested bullet\n\n1. Step one\n2. Step two",
        "## Results",
        "| Region | Q1 | Q2 |",
        "| North | 10 | 12 |",
        "> A closing quote.",
        "Line one",
        "Line two",
    ]


def build_xlsx(path):
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Budget"
    ws.append(["Item", "Cost", "Due", "Share"])
    ws.append(["Rent", 1200, datetime.date(2026, 3, 1), 0.5])
    ws.append(["Power", 300.25, datetime.date(2026, 3, 15), 0.125])
    ws.append(["Total", "=B2+B3", None, None])
    ws["D2"].number_format = "0%"
    ws["D3"].number_format = "0.0%"
    ws.merge_cells("C4:D4")
    hidden = wb.create_sheet("Secret")
    hidden.append(["do not show"])
    hidden.sheet_state = "hidden"
    notes = wb.create_sheet("Notes")
    notes["B2"] = "Owner"
    notes["C2"] = "Asha"
    wb.save(path)
    return [
        "# Budget",
        "| Item | Cost | Due | Share |",
        "| Rent | 1200 | 2026-03-01 | 50% |",
        "| Power | 300.25 | 2026-03-15 | 12.5% |",
        "# Notes",
        "| Owner | Asha |",
        "!do not show",
    ]


def build_pptx(path):
    prs = pptx.Presentation()
    s = prs.slides.add_slide(prs.slide_layouts[0])
    s.shapes.title.text = "Quarterly review"
    s.placeholders[1].text = "March 2026"
    s = prs.slides.add_slide(prs.slide_layouts[1])
    s.shapes.title.text = "Highlights"
    body = s.placeholders[1].text_frame
    body.text = "Revenue up"
    p = body.add_paragraph()
    p.text = "Mostly in the north"
    p.level = 1
    body.add_paragraph().text = "Costs flat"
    s.notes_slide.notes_text_frame.text = "Thank the sales team."
    s = prs.slides.add_slide(prs.slide_layouts[5])
    s.shapes.title.text = "Numbers"
    rows = [["Team", "Score"], ["A", "9"], ["B", "7"]]
    table = s.shapes.add_table(3, 2, Inches(1), Inches(2), Inches(4), Inches(1.5)).table
    for r, row in enumerate(rows):
        for c, value in enumerate(row):
            table.cell(r, c).text = value
    box = s.shapes.add_textbox(Inches(1), Inches(5), Inches(4), Inches(1))
    box.text_frame.text = "Source: survey"
    prs.save(path)
    return [
        "# Quarterly review",
        "March 2026",
        "# Highlights",
        "- Revenue up",
        "  - Mostly in the north",
        "- Costs flat",
        "> Thank the sales team.",
        "# Numbers",
        "| Team | Score |",
        "| A | 9 |",
        "Source: survey",
    ]


def resave(src, folder):
    """Saves the file again with LibreOffice, or returns None if it is not installed."""
    if not Path(SOFFICE).exists():
        return None
    folder.mkdir(parents=True, exist_ok=True)
    subprocess.run(
        [SOFFICE, "--headless", "--convert-to", src.suffix[1:], "--outdir", str(folder), str(src)],
        check=True,
        capture_output=True,
        timeout=120,
    )
    out = folder / src.name
    return out if out.exists() else None


def check(path, expected):
    md = subprocess.run([str(ELOFFICE), str(path)], capture_output=True, text=True, check=True).stdout
    missing = []
    for item in expected:
        if item.startswith("!"):
            if item[1:] in md:
                missing.append(f"should be absent: {item[1:]}")
        elif item not in md:
            missing.append(item)
    return md, missing


def big_files(folder):
    """A long document, a large workbook and a long presentation."""
    d = docx.Document()
    for i in range(400):
        d.add_heading(f"Section {i}", level=2)
        for j in range(5):
            d.add_paragraph(f"Paragraph {j} of section {i}, with enough words to look like real text. " * 3)
        d.add_paragraph(f"Point {i}", style="List Bullet")
    big_doc = folder / "big.docx"
    d.save(big_doc)

    wb = openpyxl.Workbook()
    ws = wb.active
    ws.append(["Id", "Name", "Amount", "Date", "Note"])
    for i in range(50_000):
        ws.append([i, f"Customer {i}", i * 1.25, datetime.date(2026, 1, 1 + i % 28), "ok"])
    big_xlsx = folder / "big.xlsx"
    wb.save(big_xlsx)

    prs = pptx.Presentation()
    for i in range(300):
        s = prs.slides.add_slide(prs.slide_layouts[1])
        s.shapes.title.text = f"Slide {i}"
        s.placeholders[1].text = f"Point one of slide {i}\nPoint two\nPoint three"
        s.notes_slide.notes_text_frame.text = f"Notes for slide {i}"
    big_pptx = folder / "big.pptx"
    prs.save(big_pptx)
    return big_doc, big_xlsx, big_pptx


def python_text(path):
    if path.suffix == ".docx":
        d = docx.Document(path)
        parts = [p.text for p in d.paragraphs]
        for t in d.tables:
            parts.extend(c.text for row in t.rows for c in row.cells)
    elif path.suffix == ".xlsx":
        wb = openpyxl.load_workbook(path, read_only=True, data_only=True)
        parts = [str(v) for ws in wb.worksheets for row in ws.iter_rows(values_only=True) for v in row if v is not None]
    else:
        prs = pptx.Presentation(path)
        parts = []
        for s in prs.slides:
            parts.extend(sh.text_frame.text for sh in s.shapes if sh.has_text_frame)
            if s.has_notes_slide:
                parts.append(s.notes_slide.notes_text_frame.text)
    return "\n".join(parts)


def timed(fn, runs=3):
    best = float("inf")
    for _ in range(runs):
        start = time.perf_counter()
        fn()
        best = min(best, time.perf_counter() - start)
    return best * 1e3


def main():
    subprocess.run(["cargo", "build", "--quiet", "--release", "-p", "eloffice"], cwd=ROOT, check=True)
    OUT.mkdir(parents=True, exist_ok=True)

    print("Content checks")
    failures = 0
    for name, build in [("sample.docx", build_docx), ("sample.xlsx", build_xlsx), ("sample.pptx", build_pptx)]:
        src = OUT / name
        expected = build(src)
        copies = [("python", src)]
        again = resave(src, OUT / "libreoffice")
        if again:
            copies.append(("LibreOffice", again))
        for writer, path in copies:
            md, missing = check(path, expected)
            status = "ok" if not missing else f"{len(missing)} missing"
            print(f"  {name:<12} written by {writer:<12} {len(expected) - len(missing)}/{len(expected)} {status}")
            for m in missing:
                print(f"      - {m}")
            if missing:
                failures += 1
                (OUT / f"{path.stem}-{writer}.md").write_text(md)

    print("\nSpeed (best of 3, milliseconds)")
    print(f"  {'file':<10} {'size':>8} {'eloffice':>10} {'python':>10}  python library")
    libraries = {".docx": "python-docx", ".xlsx": "openpyxl (read-only)", ".pptx": "python-pptx"}
    for path in big_files(OUT):
        ours = timed(lambda: subprocess.run([str(ELOFFICE), "--format", "text", str(path)], capture_output=True, check=True))
        theirs = timed(lambda: python_text(path))
        size = f"{path.stat().st_size / 1e6:.1f} MB"
        print(f"  {path.name:<10} {size:>8} {ours:>10.0f} {theirs:>10.0f}  {libraries[path.suffix]}")

    sys.exit(1 if failures else 0)


if __name__ == "__main__":
    main()
