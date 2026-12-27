#!/usr/bin/env python3
"""Compare two unit-route reports row by row.

    python3 compare_units.py BASE.json TIP.json

Prints the verdict counts, every row whose verdict or diagnostics move with
its recorded state reads, each row naming a stated member with no list, and
the run's stated members.
"""

import collections
import json
import sys


def rows(report):
    out = {}
    for unit in report.get("units", report.get("results", [])):
        path = unit.get("path") or unit.get("file") or unit.get("source")
        for row in unit.get("functions") or []:
            out[path, row["function"]] = row
    return out


def main():
    base, tip = (json.load(open(path)) for path in sys.argv[1:3])
    a, b = rows(base), rows(tip)
    status = lambda row: row.get("status") or row.get("verdict")
    for name, table in (("base", a), ("tip", b)):
        print(name, len(table), dict(sorted(collections.Counter(map(status, table.values())).items())))
    assert a and a.keys() == b.keys()
    for key in sorted(a):
        old, new = a[key], b[key]
        if status(old) == status(new) and old.get("diagnostics") == new.get("diagnostics"):
            continue
        print(f"\n{key[0]}::{key[1]}: {status(old)} -> {status(new)}")
        for text in old.get("diagnostics") or []:
            if text not in (new.get("diagnostics") or []):
                print("  -", json.dumps(text))
        for text in new.get("diagnostics") or []:
            if text not in (old.get("diagnostics") or []):
                print("  +", json.dumps(text))
        print("  reads", json.dumps(new.get("contract_dependencies", {}).get("state_reads")))
    named = [k for k, r in b.items() if "stated_members" in (r.get("contract_dependencies") or {})]
    lost = [k for k in named if "state_reads" not in b[k]["contract_dependencies"]]
    read = [k for k in named if b[k]["contract_dependencies"].get("state_reads")]
    print(f"\nrows naming a stated member {len(named)}, with reads {len(read)}, without a list {len(lost)}")
    for key in lost:
        print("  no list", *key, status(b[key]))
    print(json.dumps(tip.get("callback_members", {}).get("constructed_states"), indent=1))


if __name__ == "__main__":
    main()
