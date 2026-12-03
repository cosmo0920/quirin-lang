#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card ACCESS-PATH-RESIDUAL-CENSUS: render the per-route census summaries
(`residual_census.py classify`'s summary.json) as the report's text tables.

usage: tables.py ROUTE=SUMMARY.json [ROUTE=SUMMARY.json ...] > census.txt
"""

import json
import sys


def rows(table, order=None):
    items = sorted(table.items(), key=lambda kv: (-kv[1]["leaves"], kv[0]))
    return [f"  {k:62} {v['leaves']:6} {v['functions']:5}" for k, v in items]


def main():
    out = []
    for argument in sys.argv[1:]:
        route, path = argument.split("=", 1)
        s = json.load(open(path))
        out.append(f"=== route {route}: {s['leaves']} bound leaves in {s['functions_with_leaves']} of "
                   f"{s['unknown_functions']} Unknown functions; unbound {s['unbound']}")
        for title, key in (("family", "by_family"), ("shape (corrected)", "by_shape"),
                           ("group", "by_group"), ("group / cause", "by_group_cause")):
            out.append(f"-- by {title}: leaves functions")
            out.extend(rows(s[key]))
        for name, entry in s["entries"].items():
            out.append(f"-- {name}: {entry['leaves']} leaves / {entry['functions']} Unknown functions / "
                       f"{entry['family_sole']} sole-blocked (every diagnostic a leaf of this class)")
            for title, key in (("family", "by_family"), ("group / cause", "by_group_cause"),
                               ("position", "by_position")):
                out.append(f"   by {title}:")
                out.extend("  " + r for r in rows(entry[key]))
            if "rehomed" in entry:
                out.append("   re-homed to (corrected shape):")
                out.extend("  " + r for r in rows(entry["rehomed"]))
            out.append("   facts: " + ", ".join(f"{k} {v}" for k, v in sorted(entry["facts"].items(), key=lambda kv: -kv[1])))
        out.append("-- admissible causes ranked (sole-blocked functions, leaves, functions):")
        for r in s["ranking"]:
            out.append(f"  {r['cause']:34} {r['sole_blocked']:5} {r['leaves']:6} {r['functions']:5}  "
                       + "; ".join(r["sole_examples"][:6]))
        out.append("-- deliberate causes: functions blocked by that cause alone")
        for cause, n in sorted(s["deliberate_sole"].items(), key=lambda kv: -kv[1]):
            out.append(f"  {cause:34} {n:5}")
        out.append("")
    print("\n".join(out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
