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
| **elweb 0.1.0** | **0.963** | 0.943 | 0.983 | **0.96 ms** |
| trafilatura 2.4.0 | 0.960 | 0.942 | 0.978 | 6.74 ms |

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
| trafilatura 2.4.0 (default) | **0.928** | 0.908 | **0.948** | 8.2 ms |
| trafilatura 2.4.0 (fast) | 0.922 | 0.908 | 0.936 | 6.5 ms |
| **elweb 0.1.0** | 0.892 | 0.894 | 0.890 | **1.1 ms** |

On this set elweb is behind trafilatura, mainly on recall: it misses text on more pages.
The set was built alongside trafilatura and is part of its test suite, so trafilatura is
tuned to it; it is still the broader test (990 pages, many page types, many languages).

Two general bugs found here were fixed (a page wrapper with a large menu was removed with
the article inside it; posts written with `<br>` instead of `<p>` were not seen as prose).
After those fixes this set is no longer untouched by tuning either.
