#!/usr/bin/env python3
"""Card FQ-77: summarise a branch-pruning census stream.

Usage: python3 census.py <census.jsonl>

Rows are (function, node, edge) at the settled state; a function analysed more
than once (summary re-analysis) repeats its rows, so they are deduplicated.
"""
import collections
import json
import sys


def main():
    rows = {}
    for line in open(sys.argv[1]):
        if line.strip():
            r = json.loads(line)
            rows[(r["function"], r["node"], r["edge"])] = r
    out = {
        "raw_lines": sum(1 for line in open(sys.argv[1]) if line.strip()),
        "distinct_edges": len(rows),
        "distinct_functions": len({k[0] for k in rows}),
        "by_role_arm": {
            f"{role}/{arm}": n
            for (role, arm), n in sorted(
                collections.Counter((r["role"], r["arm"]) for r in rows.values()).items()
            )
        },
    }
    print(json.dumps(out, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
