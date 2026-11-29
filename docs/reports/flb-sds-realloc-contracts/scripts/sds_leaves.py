#!/usr/bin/env python3
"""sds_leaves.py REPORT -- FLB-SDS-REALLOC-CONTRACTS probe: in one `current`
report, the status totals, and for each `flb_sds_*` callee the number of
`call to uncontracted function flb_sds_*` leaves, the Unknown rows naming it,
and the Unknown rows whose every leaf is an uncontracted call to it (the rows
it alone blocks), plus the rows whose every leaf is an uncontracted flb_sds
call of any name. Also lists rows naming the card's rule 109 key."""
import collections
import json
import re
import sys

LEAF = re.compile(r"call to uncontracted function `?(flb_sds_\w+)")


def main() -> int:
    data = json.load(open(sys.argv[1]))
    status = collections.Counter()
    leaves = collections.Counter()
    rows = collections.Counter()
    alone = collections.Counter()
    sds_only = []
    rule109 = []
    for unit in data["units"]:
        for function in unit["functions"]:
            status[function["status"]] += 1
            descriptions = [d["description"] for d in function["diagnostics"]]
            if any("reallocation-co-actual" in d for d in descriptions):
                rule109.append(f'{unit["file"]}::{function["function"]}')
            if function["status"] != "Unknown":
                continue
            names = [m.group(1) for d in descriptions for m in [LEAF.search(d)] if m]
            for name in names:
                leaves[name] += 1
            for name in set(names):
                rows[name] += 1
            if names and len(names) == len(descriptions):
                if len(set(names)) == 1:
                    alone[names[0]] += 1
                sds_only.append(f'{unit["file"]}::{function["function"]}')
    json.dump({
        "status": dict(sorted(status.items())),
        "callees": {name: {"leaves": leaves[name], "rows": rows[name], "alone": alone[name]}
                    for name in sorted(leaves)},
        "rows_blocked_only_by_flb_sds": len(sds_only),
        "rule109_rows": sorted(rule109),
    }, sys.stdout, indent=1)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
