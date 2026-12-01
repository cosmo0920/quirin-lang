#!/usr/bin/env python3
"""upper_bound.py REPORT NAMES_FILE -- W44-CALLEE-NO-CORPUS-BODY probe: in
one `current` report, the Unknown rows that name at least one callee listed
in NAMES_FILE (one per line) in a `call to uncontracted function` leaf, and
of those the rows whose EVERY diagnostic is such a leaf (the upper bound on
rows the declarations can free: a declaration can still expose a finding or
an unresolved identity), and the rows left with exactly one other leaf."""
import json
import re
import sys

LEAF = re.compile(r"call to uncontracted function `?([A-Za-z_]\w*)")


def main() -> int:
    names = {line.strip() for line in open(sys.argv[2]) if line.strip()}
    data = json.load(open(sys.argv[1]))
    touched = 0
    freed = []
    one_left = []
    for unit in data["units"]:
        for function in unit["functions"]:
            if function["status"] != "Unknown":
                continue
            descriptions = [d["description"] for d in function["diagnostics"]]
            callees = [m.group(1) if m else None for m in map(LEAF.search, descriptions)]
            if not any(c in names for c in callees):
                continue
            touched += 1
            rest = [d for d, c in zip(descriptions, callees) if c not in names]
            row = f'{unit["file"]}::{function["function"]}'
            if not rest:
                freed.append(row)
            elif len(rest) == 1:
                one_left.append([row, rest[0]])
    json.dump({"touched": touched, "upper_bound_freed": sorted(freed),
               "one_other_leaf": sorted(one_left)}, sys.stdout, indent=1)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
