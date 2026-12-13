#!/usr/bin/env python3
"""Score elpdf and the Python PDF libraries on olmOCR-bench.

olmOCR-bench (allenai/olmOCR-bench, ODC-BY) holds real PDF pages with pass/fail checks
written by people. This script uses the four categories that have a text layer:

    headers_footers   running headers and footers must be left out    (absent)
    multi_column      text must come out in reading order             (order)
    long_tiny_text    small text must be read                         (present)
    tables            cells must sit next to the right neighbours     (table)

The other categories are scans (elpdf does no OCR) and LaTeX maths.

The checks are run by the benchmark's own scoring code (allenai/olmocr, Apache-2.0),
fetched at a fixed commit, so the scores follow its rules exactly.

    bench/.venv/bin/pip install pypdf pdfplumber pymupdf rapidfuzz fuzzysearch beautifulsoup4 tqdm
    ELPDF_PDFIUM=/path/to/libpdfium.dylib bench/.venv/bin/python bench/olmocr_eval.py

Data goes to bench/data/olmocr (PDFs and tests from Hugging Face, about 190 MB).
Options: --readers elpdf,pymupdf  --half even|odd  --fresh (ignore cached outputs)
"""

import argparse
import importlib
import json
import subprocess
import sys
import time
import types
import urllib.request
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "bench" / "data" / "olmocr"
ELPDF = ROOT / "target" / "release" / "elpdf"
DATASET = "https://huggingface.co/datasets/allenai/olmOCR-bench/resolve/main/bench_data"
SCORER_COMMIT = "f7cfe4c22098b154c76b6ec950d1c0a464eecf8d"
SCORER = f"https://raw.githubusercontent.com/allenai/olmocr/{SCORER_COMMIT}/olmocr"

CATEGORIES = {
    "headers_footers": "headers_footers.jsonl",
    "multi_column": "multi_column.jsonl",
    "long_tiny_text": "long_tiny_text.jsonl",
    "tables": "table_tests.jsonl",
}


def fetch(url, path):
    if path.exists() and path.stat().st_size > 0:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with urllib.request.urlopen(url) as r:
        path.write_bytes(r.read())


def get_data():
    for name in CATEGORIES.values():
        fetch(f"{DATASET}/{name}", DATA / name)
    pdfs = sorted({json.loads(l)["pdf"] for n in CATEGORIES.values()
                   for l in (DATA / n).read_text().splitlines() if l.strip()})
    with ThreadPoolExecutor(8) as pool:
        list(pool.map(lambda p: fetch(f"{DATASET}/pdfs/{p}", DATA / "pdfs" / p), pdfs))
    return pdfs


def load_scorer():
    """Imports the benchmark's tests.py; the maths renderer is not needed here."""
    code = DATA / "code"
    fetch(f"{SCORER}/bench/tests.py", code / "olmocr" / "bench" / "tests.py")
    fetch(f"{SCORER}/bench/table_parsing.py", code / "olmocr" / "bench" / "table_parsing.py")
    fetch(f"{SCORER}/repeatdetect.py", code / "olmocr" / "repeatdetect.py")
    for package in ("olmocr", "olmocr/bench", "olmocr/bench/katex"):
        (code / package).mkdir(parents=True, exist_ok=True)
        (code / package / "__init__.py").touch()
    (code / "olmocr" / "bench" / "katex" / "render.py").write_text(
        "def render_equation(*a, **k):\n    raise NotImplementedError\n\n"
        "def compare_rendered_equations(*a, **k):\n    raise NotImplementedError\n"
    )
    sys.path.insert(0, str(code))
    return importlib.import_module("olmocr.bench.tests")


# Readers: each returns the page's text, as Markdown where the reader can.

def read_elpdf(path):
    out = subprocess.run([str(ELPDF), str(path)], capture_output=True, text=True)
    return out.stdout if out.returncode == 0 else ""


def read_pymupdf(path):
    import pymupdf
    with pymupdf.open(path) as pdf:
        return "\n".join(p.get_text() for p in pdf)


def read_pypdf(path):
    import pypdf
    return "\n".join(p.extract_text() or "" for p in pypdf.PdfReader(path).pages)


def read_pdfplumber(path):
    import pdfplumber
    with pdfplumber.open(path) as pdf:
        return "\n".join(p.extract_text() or "" for p in pdf.pages)


READERS = {
    "elpdf": read_elpdf,
    "pymupdf": read_pymupdf,
    "pypdf": read_pypdf,
    "pdfplumber": read_pdfplumber,
}


def outputs(reader, pdfs, fresh):
    """Runs a reader on every PDF, caching the results. Returns texts and seconds."""
    cache = DATA / "out" / reader
    texts, seconds = {}, 0.0
    for pdf in pdfs:
        out = cache / (pdf + ".md")
        if out.exists() and not fresh:
            texts[pdf] = out.read_text()
            continue
        start = time.perf_counter()
        try:
            text = READERS[reader](DATA / "pdfs" / pdf)
        except Exception as e:  # a reader that crashes on a file fails its tests
            print(f"  {reader} failed on {pdf}: {e}", file=sys.stderr)
            text = ""
        seconds += time.perf_counter() - start
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(text)
        texts[pdf] = text
    return texts, seconds


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--readers", default=",".join(READERS))
    ap.add_argument("--half", choices=["even", "odd"], help="only every other PDF")
    ap.add_argument("--fresh", action="store_true", help="ignore cached outputs")
    ap.add_argument("--failures", help="write failed tests for this reader to bench/results/")
    args = ap.parse_args()

    pdfs = get_data()
    if args.half:
        pdfs = pdfs[0 if args.half == "even" else 1::2]
    keep = set(pdfs)
    scorer = load_scorer()
    tests = {cat: [t for t in scorer.load_tests(str(DATA / name)) if t.pdf in keep]
             for cat, name in CATEGORIES.items()}

    readers = args.readers.split(",")
    scores = {}
    for reader in readers:
        texts, seconds = outputs(reader, pdfs, args.fresh)
        per_cat, failed = {}, []
        for cat, cat_tests in tests.items():
            passed = 0
            for t in cat_tests:
                ok, why = t.run(texts.get(t.pdf, ""))
                passed += ok
                if not ok:
                    failed.append({"category": cat, "id": t.id, "pdf": t.pdf, "type": t.type, "why": why})
            per_cat[cat] = passed / len(cat_tests) if cat_tests else 0.0
        scores[reader] = (per_cat, seconds, len(pdfs))
        if args.failures == reader:
            out = ROOT / "bench" / "results" / f"olmocr_failures_{reader}.json"
            out.parent.mkdir(exist_ok=True)
            out.write_text(json.dumps(failed, indent=1))
            print(f"{len(failed)} failures written to {out.relative_to(ROOT)}")

    counts = {cat: len(t) for cat, t in tests.items()}
    print(f"\n{len(pdfs)} PDFs, {sum(counts.values())} tests"
          + (f" ({args.half} half)" if args.half else "") + "\n")
    print("| Category | Tests | " + " | ".join(readers) + " |")
    print("|---|---|" + "---|" * len(readers))
    for cat in CATEGORIES:
        print(f"| {cat} | {counts[cat]} | " + " | ".join(f"{scores[r][0][cat] * 100:.1f}" for r in readers) + " |")
    print("| **Average** | | " + " | ".join(
        f"**{sum(scores[r][0].values()) / len(CATEGORIES) * 100:.1f}**" for r in readers) + " |")
    timed = [r for r in readers if scores[r][1] > 0]
    if timed:
        print("\nTime per page (this run, uncached): " + ", ".join(
            f"{r} {scores[r][1] / scores[r][2] * 1000:.0f} ms" for r in timed))


if __name__ == "__main__":
    main()
