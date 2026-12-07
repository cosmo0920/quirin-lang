#!/usr/bin/env python3
"""Card R131-CONST-REFINES-MUT: compare the base and change summaries of the
parity run (scripts/parity_run.sh). Prints every unit or function whose
verdict moved, every unit whose reason changed, and the diagnostics naming
the watched functions that differ. Exit 0 when no verdict moved.

Usage: compare.py BASE_SUMMARY.json CHANGE_SUMMARY.json
"""

import json
import sys


def main():
    base = json.load(open(sys.argv[1], encoding="utf-8"))
    change = json.load(open(sys.argv[2], encoding="utf-8"))
    base_units = {u["unit"]: u for u in base["units"]}
    change_units = {u["unit"]: u for u in change["units"]}
    moved = 0
    if base_units.keys() != change_units.keys():
        print("unit sets differ:", sorted(base_units.keys() ^ change_units.keys()))
        moved += 1
    for key in sorted(base_units.keys() & change_units.keys()):
        b, c = base_units[key], change_units[key]
        if b["status"] != c["status"]:
            print(f"unit {key}: {b['status']} -> {c['status']}")
            moved += 1
        if b["reason"] != c["reason"]:
            print(f"unit {key}: reason changed (verdict {c['status']})")
        for name in sorted(b["functions"].keys() | c["functions"].keys()):
            bs, cs = b["functions"].get(name), c["functions"].get(name)
            if bs != cs:
                print(f"function {key}:{name}: {bs} -> {cs}")
                moved += 1
        if b["diagnostics_naming_changed_functions"] != c["diagnostics_naming_changed_functions"]:
            print(f"unit {key}: diagnostics naming the watched functions differ")
    print("base counts", base["function_status_counts"])
    print("change counts", change["function_status_counts"])
    print("moved verdicts:", moved)
    return 0 if moved == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
