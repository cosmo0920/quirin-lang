#!/usr/bin/env python3
"""suite_census.py CENSUS.jsonl OUT.json -- card FORGET-MARK-BORROWED-USE: reduce
the QCORE_FORGET_USE_CENSUS stream of a gateway-suite run (suite-census.sh)
to one entry per distinct borrowed use of a forget-marked identity (test,
function, use line, callee, actual, clauses), with the number of analysis runs
that recorded it, the tests involved, and the raw stream's line count and
SHA-256. Probe marker lines ({"probe": ...}) are skipped."""
import collections
import hashlib
import json
import sys


def main() -> int:
    path, out_path = sys.argv[1], sys.argv[2]
    raw = open(path, "rb").read()
    lines = raw.decode().splitlines()
    uses = collections.Counter()
    for line in lines:
        record = json.loads(line)
        if "probe" in record:
            continue
        key = (record["test"], record["function"], record["line"], record["called"],
               record["place"], tuple(tuple(clause) for clause in record["clauses"]))
        uses[key] += 1
    out = {
        "raw_lines": len(lines),
        "raw_sha256": hashlib.sha256(raw).hexdigest(),
        "uses": [
            {"test": k[0], "function": k[1], "line": k[2], "called": k[3], "place": k[4],
             "clauses": [list(c) for c in k[5]], "analysis_runs": n}
            for k, n in sorted(uses.items())
        ],
        "tests": sorted({k[0] for k in uses}),
    }
    with open(out_path, "w") as handle:
        json.dump(out, handle, indent=1)
        handle.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
