#!/usr/bin/env python3
"""refused_rows.py REPORT -- every row of a full resource report with a
relational refusal leaf (census.py's markers): file, function, occurrence,
status and the refusal leaves, as JSON lines."""
import collections
import json
import sys

MARKERS = ("relational-untested", "relational-withdrawn", "callback-handoff-direct")


def main() -> int:
    data = json.load(open(sys.argv[1]))
    for unit in data["units"]:
        seen = collections.Counter()
        for function in unit["functions"]:
            seen[function["function"]] += 1
            hits = [f"{d.get('origin')}: {d.get('description')}" for d in function.get("diagnostics", [])
                    if any(m in d.get("description", "") for m in MARKERS)]
            if hits:
                print(json.dumps({"file": unit["file"], "function": function["function"],
                                  "occurrence": seen[function["function"]],
                                  "status": function["status"], "refusals": hits}, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
