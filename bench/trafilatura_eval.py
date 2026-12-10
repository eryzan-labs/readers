#!/usr/bin/env python3
"""Benchmark elweb on trafilatura's own evaluation set.

    python3 -m venv bench/.venv && bench/.venv/bin/pip install trafilatura
    bench/.venv/bin/python bench/trafilatura_eval.py

About 990 multilingual pages (news, blogs, government and company sites). For each page
the set lists text that must appear in the output and text that must not. Scoring uses
the set's own code (tests/eval_common.py), unchanged.

Each page is decoded once, with trafilatura's decoder, and both tools receive the same
text. The pages are downloaded into bench/data/ and are not stored in this repository.
"""

import json
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "bench" / "data"
SRC = DATA / "trafilatura-src"
TESTS = SRC / "tests"
HTML = DATA / "teval-html"
OUT = DATA / "teval-elweb.json"
REPO = "https://github.com/adbar/trafilatura"


def run(cmd, **kw):
    print("+", " ".join(str(c) for c in cmd), file=sys.stderr)
    subprocess.run(cmd, check=True, **kw)


def main():
    if not SRC.exists():
        DATA.mkdir(parents=True, exist_ok=True)
        run(["git", "clone", "--depth", "1", REPO, str(SRC)])
    sys.path.insert(0, str(TESTS))
    import trafilatura  # noqa: PLC0415
    from eval_common import (  # noqa: PLC0415
        RUNNERS,
        ConfusionMatrix,
        count_item,
        load_evaldata,
        read_corpus,
        validate,
    )
    from trafilatura.utils import decode_file  # noqa: PLC0415

    evaldata = load_evaldata(str(TESTS))
    validate(evaldata)
    corpus = read_corpus(str(TESTS), evaldata)
    urls = sorted(corpus)

    # Decode once; both tools get the same text.
    HTML.mkdir(parents=True, exist_ok=True)
    texts = {}
    for i, url in enumerate(urls):
        text = decode_file(corpus[url][1])
        texts[url] = text
        (HTML / f"{i:04}.html").write_text(text, encoding="utf8")

    run(
        ["cargo", "run", "--quiet", "--release", "-p", "elweb", "--example", "bench",
         "--", str(HTML), str(OUT)],
        cwd=ROOT,
    )
    elweb_out = json.loads(OUT.read_text())["output"]

    results = {}
    elweb = ConfusionMatrix()
    for i, url in enumerate(urls):
        elweb.add(count_item(evaldata[url], elweb_out[f"{i:04}"]["articleBody"]))
    results["elweb"] = (elweb, None)

    for mode, fn in RUNNERS.items():
        matrix = ConfusionMatrix()
        start = time.perf_counter()
        for url in urls:
            try:
                result = fn(texts[url])
            except Exception:  # a crash counts as a full miss, as in the original script
                result = None
            matrix.add(count_item(evaldata[url], result))
        elapsed = (time.perf_counter() - start) * 1e3 / len(urls)
        results[f"trafilatura {trafilatura.__version__} ({mode})"] = (matrix, elapsed)

    print(f"\n{len(urls)} pages\n")
    print(f"{'Extractor':<34} {'F1':>6} {'Prec':>6} {'Recall':>6}  ms/page")
    for name, (m, ms) in sorted(results.items(), key=lambda kv: -kv[1][0].f1()):
        p, r, _, f1 = m.scores()
        timing = f"{ms:7.2f}" if ms is not None else "  (see above)"
        print(f"{name:<34} {f1:6.3f} {p:6.3f} {r:6.3f}  {timing}")


if __name__ == "__main__":
    main()
