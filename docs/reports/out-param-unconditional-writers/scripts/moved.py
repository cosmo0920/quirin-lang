#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card OUT-PARAM-UNCONDITIONAL-WRITERS: compare two function-linker reports
row by row.

    python3 moved.py BASE/resource-diagnostics.json TIP/resource-diagnostics.json

A row is (unit, function). Its custody verdict is the leaf's; its source
review rows are the leaf's `source_observations` (each an Unknown the audit
prints as `source review Unknown`). The row reads Safe only when the custody
verdict is Safe and no source review row remains. Prints JSON: totals, every
moved custody verdict, every removed or added source review row, and the
rows whose reading moved from Unknown to Safe.
"""
import json
import sys


def rows(path):
    report = json.load(open(path))
    out = {}
    for unit in report["units"]:
        for name, leaf in unit["functions"].items():
            obs = sorted(
                f"{o['kind']}|{o['site']}|{o['message']}"
                for o in leaf.get("source_observations", [])
            )
            out[(unit["unit_label"], name)] = (leaf["verdict"], obs, leaf.get("diagnostics", []))
    return out


def reading(verdict, obs):
    if verdict == "Safe" and obs:
        return "Unknown"
    return verdict


def main():
    base, tip = rows(sys.argv[1]), rows(sys.argv[2])
    assert base.keys() == tip.keys(), "row sets differ"
    result = {
        "rows": len(base),
        "base_source_review_rows": sum(len(v[1]) for v in base.values()),
        "tip_source_review_rows": sum(len(v[1]) for v in tip.values()),
        "custody_verdict_moves": [],
        "custody_diagnostic_changes": [],
        "removed_source_review_rows": [],
        "added_source_review_rows": [],
        "reading_moves": [],
    }
    for key in sorted(base):
        (bv, bo, bd), (tv, to, td) = base[key], tip[key]
        label = f"{key[0]}::{key[1]}"
        if bv != tv:
            result["custody_verdict_moves"].append([label, bv, tv])
        if bd != td:
            result["custody_diagnostic_changes"].append(label)
        for row in sorted(set(bo) - set(to)):
            result["removed_source_review_rows"].append([label, row])
        for row in sorted(set(to) - set(bo)):
            result["added_source_review_rows"].append([label, row])
        if reading(bv, bo) != reading(tv, to):
            result["reading_moves"].append([label, reading(bv, bo), reading(tv, to)])
    json.dump(result, sys.stdout, indent=1)
    print()


if __name__ == "__main__":
    main()
