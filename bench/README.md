# Benchmarks

## Article Extraction Benchmark

[Article Extraction Benchmark](https://github.com/scrapinghub/article-extraction-benchmark)
(MIT licence): 181 news and blog pages, each with the correct article text. Scores
compare overlapping 4-word sequences between an extractor's text and the correct text,
using the benchmark's own `evaluate.py`, unchanged.

```bash
python3 bench/run.py                                   # elweb
python3 -m venv bench/.venv && bench/.venv/bin/pip install trafilatura
bench/.venv/bin/python bench/run.py --trafilatura      # elweb and trafilatura
python3 bench/analyze.py                               # elweb's weakest pages
```

The pages are downloaded into `bench/data/` on first run and are not stored in this
repository.

### Results

Measured on an Apple Silicon MacBook Pro, single thread, release build. Speed is
extraction time only, excluding file reading.

| Extractor | F1 | Precision | Recall | Time per page |
|---|---|---|---|---|
| **elweb 0.1.0** | **0.965** | 0.945 | 0.986 | **1.3 ms** |
| trafilatura 2.4.0 | 0.960 | 0.942 | 0.978 | 6.3 ms |

Other results published with the benchmark: rs_trafilatura 0.970, go-trafilatura 0.960,
Readability.js 0.947, newspaper 0.949.

### Notes

- Differences of about 0.005 F1 are within the benchmark's error margin (±0.005–0.006).
- elweb's rules were tuned while looking at this benchmark's failures. The fixes are
  general (wrapper class names, loose text, split articles, link lists), but results on a
  second, independent set are the fairer test.
- The benchmark compares plain text. elweb's text output leaves out images and their
  captions, and the benchmark runner drops the first heading when it repeats the page
  title, because the benchmark stores the title separately.

## trafilatura evaluation set

trafilatura's own [evaluation set](https://github.com/adbar/trafilatura/tree/master/tests)
(Apache-2.0): 990 multilingual pages (news, blogs, recipes, forums, government and company
sites). For each page it lists text that must appear and text that must not. Scored with
the set's own `eval_common.py`, unchanged. Each page is decoded once and both tools get
the same text.

```bash
bench/.venv/bin/python bench/trafilatura_eval.py
```

| Extractor | F1 | Precision | Recall | Time per page |
|---|---|---|---|---|
| trafilatura 2.4.0 (default) | **0.928** | **0.908** | **0.948** | 8.0 ms |
| trafilatura 2.4.0 (fast) | 0.922 | **0.908** | 0.936 | 6.7 ms |
| **elweb 0.1.0** | 0.902 | 0.891 | 0.913 | **1.3 ms** |

On this set elweb is behind trafilatura, mainly on recall: it misses text on more pages.
The set was built alongside trafilatura and is part of its test suite, so trafilatura is
tuned to it; it is still the broader test (990 pages, many page types, many languages).

This set has been used for tuning, so it is no longer an untouched test. To keep that
honest, changes were made while looking only at the even-numbered pages; the odd-numbered
half was held back and only scored:

| elweb on the trafilatura set | Before tuning | After tuning |
|---|---|---|
| Tuning half (495 pages) | 0.894 | 0.902 |
| Held-back half (495 pages) | 0.889 | 0.901 |

The held-back half improved as much as the tuning half, so the changes are general rules
rather than fixes for particular sites. The remaining gap is mostly page types other than
articles: product pages, photo galleries with text in captions, event listings and forums.

## Office files

```bash
bench/.venv/bin/pip install python-docx openpyxl python-pptx
bench/.venv/bin/python bench/office_eval.py
```

Writes sample Word, Excel and PowerPoint files with python-docx, openpyxl and
python-pptx, saves each again with LibreOffice when it is installed, and checks that
eloffice's Markdown holds every expected heading, list, table row and note. Then times
eloffice and the Python libraries reading the text of a 400-section document, a
50,000-row workbook and a 300-slide presentation.

| File | eloffice | Python library |
|---|---|---|
| Word, 400 sections | 7 ms | 37 ms (python-docx) |
| Excel, 50,000 rows | 257 ms | 662 ms (openpyxl, read-only) |
| PowerPoint, 300 slides | 16 ms | 61 ms (python-pptx) |

eloffice is timed through its command, so its times include starting the program. The
Python libraries return plain text only; eloffice also builds headings, lists and tables.

## PDF files

```bash
bench/.venv/bin/pip install python-docx pillow pypdf pdfplumber pymupdf
ELPDF_PDFIUM=/path/to/libpdfium.dylib bench/.venv/bin/python bench/pdf_eval.py
```

Writes sample documents with python-docx and turns them into PDFs with LibreOffice: a
report with headings, nested lists, a table, a running header and page numbers; a page
with two columns; and a scanned page. Checks that elpdf's Markdown holds each in the
right form (21 checks, all pass), then compares elpdf with the Python libraries on the
checks that apply to plain text, and times each reading a 56-page report.

| | elpdf | pypdf 7.3.1 | pdfplumber 0.11.11 | PyMuPDF 2.2 |
|---|---|---|---|---|
| Columns in reading order | yes | yes | yes | yes |
| Running headers removed | yes | no | no | no |
| Page numbers removed | yes | no | no | no |
| Ligatures whole | yes | yes | yes | yes |
| Table row together | yes | yes | yes | yes |
| 56 pages | 108 ms | 569 ms | 1,571 ms | 117 ms |

elpdf is timed through its command, so its times include starting the program and
loading PDFium. The Python libraries return plain text only; elpdf also builds headings,
lists and tables. PyMuPDF is licensed under the AGPL or a commercial licence; elpdf and
PDFium are under permissive licences.

## olmOCR-bench

```bash
bench/.venv/bin/pip install pypdf pdfplumber pymupdf rapidfuzz fuzzysearch beautifulsoup4 tqdm
ELPDF_PDFIUM=/path/to/libpdfium.dylib bench/.venv/bin/python bench/olmocr_eval.py
```

[olmOCR-bench](https://huggingface.co/datasets/allenai/olmOCR-bench) (ODC-BY) holds real
PDF pages with pass/fail checks written by people. The script downloads the four
categories that have a text layer (747 PDFs, about 190 MB), runs each reader, and scores
the output with the benchmark's own `tests.py` from
[allenai/olmocr](https://github.com/allenai/olmocr) (Apache-2.0), fetched at a fixed
commit. Each category scores the share of its checks that pass.

| Category | Tests | elpdf | PyMuPDF 2.2 | pypdf 7.3.1 | pdfplumber 0.11.11 |
|---|---|---|---|---|---|
| headers_footers | 760 | 62.2 | 39.3 | 39.6 | 42.2 |
| multi_column | 884 | 60.2 | 55.4 | 54.6 | 10.0 |
| long_tiny_text | 442 | 60.6 | 49.1 | 47.3 | 7.7 |
| tables | 1022 | 39.7 | 0.1 | 0.1 | 0.1 |
| **Average** | | **55.7** | **36.0** | **35.4** | **15.0** |

elpdf was tuned on the even-numbered PDFs only (`--half even`): 44.4 before, 59.0 after.
The odd half was held back and checked at the end: 38.8 before, 51.8 after.

Notes:

- The Python libraries return plain text, so they cannot pass table checks, which look
  for Markdown or HTML tables. They are included to show where plain text stands.
- 81 of the pages have no text layer; no reader here can pass their checks.
- The header and footer checks only test that text is absent, so the other categories
  guard against removing too much.
- elpdf writes `*` and `_` in text as `\*` and `\_`, as Markdown requires; the scorer
  compares raw characters, so a few checks fail on that alone.
- The scans and LaTeX maths categories are left out: elpdf does no OCR and writes
  formulas as plain text.
