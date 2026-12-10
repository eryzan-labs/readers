#!/usr/bin/env python3
"""Benchmark elweb on the Article Extraction Benchmark.

    python3 bench/run.py              # elweb only
    bench/.venv/bin/python bench/run.py --trafilatura  # also score and time trafilatura

Downloads the benchmark (https://github.com/scrapinghub/article-extraction-benchmark,
MIT licence) into bench/data/ on first run. The pages are not stored in this repository.
Scores are computed with the benchmark's own evaluate.py, unchanged.
"""

import argparse
import gzip
import json
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DATA = ROOT / "bench" / "data"
AEB = DATA / "aeb"
HTML = DATA / "aeb-html"
RESULTS = ROOT / "bench" / "results"
REPO = "https://github.com/scrapinghub/article-extraction-benchmark"


def run(cmd, **kw):
    print("+", " ".join(str(c) for c in cmd), file=sys.stderr)
    subprocess.run(cmd, check=True, **kw)


def prepare():
    if not AEB.exists():
        DATA.mkdir(parents=True, exist_ok=True)
        run(["git", "clone", "--depth", "1", REPO, str(AEB)])
    HTML.mkdir(parents=True, exist_ok=True)
    for path in sorted((AEB / "html").glob("*.html.gz")):
        target = HTML / (path.name[: -len(".gz")])
        if not target.exists():
            with gzip.open(path, "rt", encoding="utf8") as f:
                target.write_text(f.read(), encoding="utf8")


def run_elweb():
    run(
        ["cargo", "run", "--quiet", "--release", "-p", "elweb", "--example", "bench",
         "--", str(HTML), str(AEB / "output" / "elweb.json")],
        cwd=ROOT,
    )


def run_trafilatura():
    """Scores and times the installed trafilatura on the same pages."""
    import trafilatura  # noqa: PLC0415

    pages = {p.stem: p.read_text(encoding="utf8") for p in sorted(HTML.glob("*.html"))}
    output = {}
    start = time.perf_counter()
    for key, html in pages.items():
        output[key] = {"articleBody": trafilatura.extract(html, include_comments=False) or ""}
    total = (time.perf_counter() - start) * 1e3
    name = f"trafilatura_{trafilatura.__version__.replace('.', '_')}"
    (AEB / "output" / f"{name}.json").write_text(
        json.dumps({"version": trafilatura.__version__, "output": output})
    )
    print(
        f"trafilatura {trafilatura.__version__}: {len(pages)} pages, "
        f"{total:.1f} ms total, {total / len(pages):.2f} ms per page",
        file=sys.stderr,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--trafilatura", action="store_true", help="also score and time the installed trafilatura"
    )
    args = parser.parse_args()

    prepare()
    run_elweb()
    if args.trafilatura:
        run_trafilatura()

    RESULTS.mkdir(exist_ok=True)
    scores = RESULTS / "aeb-scores.json"
    run([sys.executable, "evaluate.py", "--n-bootstrap", "200", "--output", str(scores)], cwd=AEB)
    data = json.loads(scores.read_text())
    ranked = sorted(data.items(), key=lambda kv: kv[1]["f1"], reverse=True)
    print("\nRank  Extractor              F1     Precision  Recall")
    for i, (name, m) in enumerate(ranked, 1):
        if i <= 10 or name == "elweb" or name.startswith("trafilatura"):
            mark = "  <--" if name == "elweb" else ""
            print(f"{i:>4}  {name:<20} {m['f1']:.3f}  {m['precision']:.3f}      {m['recall']:.3f}{mark}")


if __name__ == "__main__":
    main()
