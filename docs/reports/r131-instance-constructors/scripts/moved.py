#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card R131-INSTANCE-CONSTRUCTORS: list every function row whose status or
reason differs between two `quirin-audit current` reports, with both reasons,
and whether the function's unit calls one of the four constructors.
Usage: moved.py BASE.json CHANGE.json"""
import json
import sys

CONSTRUCTORS = ("flb_custom_new", "flb_filter_new", "flb_input_new", "flb_output_new")


def rows(path):
    with open(path, encoding="utf-8") as handle:
        report = json.load(handle)
    out = {}
    seen = {}
    for unit in report["units"]:
        n = seen.get(unit["file"], 0)
        seen[unit["file"]] = n + 1
        for f in unit.get("functions", []):
            out[(f"{unit['file']}#{n}", f["function"])] = (f["status"], f.get("reason"))
    return out


base, change = rows(sys.argv[1]), rows(sys.argv[2])
moved = []
for key in sorted(set(base) | set(change)):
    b, c = base.get(key), change.get(key)
    if b != c:
        moved.append({"unit": key[0], "function": key[1],
                      "base": b and b[0], "change": c and c[0],
                      "status_moved": (b and b[0]) != (c and c[0]),
                      "base_reason": b and b[1], "change_reason": c and c[1],
                      "reason_names_a_constructor": any(
                          name in str(b and b[1]) + str(c and c[1]) for name in CONSTRUCTORS)})
json.dump({"rows": len(base), "differing": len(moved),
           "status_moved": sum(m["status_moved"] for m in moved), "moved": moved},
          sys.stdout, indent=1)
print()
