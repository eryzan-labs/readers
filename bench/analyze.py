#!/usr/bin/env python3
"""Per-page scores for one extractor, worst first, to see where it fails.

    python3 bench/analyze.py [extractor] [--top N]

Run bench/run.py first. Uses the benchmark's own scoring functions.
"""

import argparse
import json
import sys
from pathlib import Path

AEB = Path(__file__).resolve().parent / "data" / "aeb"
sys.path.insert(0, str(AEB))
from evaluate import precision_score, recall_score, string_shingle_matching  # noqa: E402


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("extractor", nargs="?", default="elweb")
    parser.add_argument("--top", type=int, default=25)
    args = parser.parse_args()

    truth = json.loads((AEB / "ground-truth.json").read_text())
    pred = json.loads((AEB / "output" / f"{args.extractor}.json").read_text())
    pred = pred.get("output", pred)

    rows = []
    for key, item in truth.items():
        tp, fp, fn = string_shingle_matching(item["articleBody"], pred[key].get("articleBody") or "")
        p, r = precision_score(tp, fp, fn), recall_score(tp, fp, fn)
        f1 = 2 * p * r / (p + r) if p + r else 0.0
        rows.append((f1, p, r, key, item.get("url", "")))

    rows.sort()
    print(f"{'F1':>5} {'prec':>5} {'rec':>5}  id        url")
    for f1, p, r, key, url in rows[: args.top]:
        print(f"{f1:5.2f} {p:5.2f} {r:5.2f}  {key[:8]}  {url[:80]}")
    low_p = sum(1 for row in rows if row[1] < 0.8)
    low_r = sum(1 for row in rows if row[2] < 0.8)
    print(f"\npages with precision < 0.8: {low_p}   recall < 0.8: {low_r}   of {len(rows)}")


if __name__ == "__main__":
    main()
