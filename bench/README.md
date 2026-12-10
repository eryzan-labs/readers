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
| **elweb 0.1.0** | **0.965** | 0.952 | 0.979 | **0.96 ms** |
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
