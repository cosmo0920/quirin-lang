#!/usr/bin/env python3
"""probe_marks.py BASE.jsonl TIP.jsonl -- card FORGET-PUBLISHED-STALE-MARK:
the settled marks of the probe fixtures, per program, from two
QCORE_MARK_CENSUS streams of `forget_published_rows_in_both_orders` run with
QCORE_FORGET_PUBLISHED_PROBE set (the test writes a {"probe": ...} line before
each program). Each mark is (exit line, site, acquisition line, held,
witnessed, claimable, marker lines), deduplicated (an analysis may run more
than once per program)."""
import json
import sys


def marks(path):
    out = {}
    current = None
    for line in open(path):
        record = json.loads(line)
        if "probe" in record:
            current = record["probe"]
            out[current] = set()
            continue
        out[current].add((
            record["exit_line"], record["site"], record["acquisition_line"],
            record["held"], record["witnessed"], record["claimable"],
            tuple(marker[0] for marker in record["markers"]),
        ))
    return {key: sorted(value) for key, value in out.items()}


def main() -> int:
    base, tip = marks(sys.argv[1]), marks(sys.argv[2])
    rows = [
        {"program": key, "base": base.get(key), "tip": tip.get(key)}
        for key in tip
    ]
    print(json.dumps(rows, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
