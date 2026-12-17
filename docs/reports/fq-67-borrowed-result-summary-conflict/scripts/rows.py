#!/usr/bin/env python3
"""FQ-67: compare two `current --report` files row by row.

    python3 rows.py BASE.json TIP.json
"""
import json
import sys
from collections import Counter


def rows(path):
    data = json.load(open(path))
    out = {}
    for unit in data["units"]:
        name = unit["file"].split("/")[-1]
        for function in unit["functions"]:
            diagnostics = sorted(json.dumps(d, sort_keys=True) for d in function["diagnostics"])
            out[(name, function["function"])] = (function.get("status"), diagnostics)
        for function in unit.get("not_projected", []):
            out[(name, function)] = ("not_projected", [])
    return out


base, tip = rows(sys.argv[1]), rows(sys.argv[2])
print("base", dict(Counter(v[0] for v in base.values())))
print("tip ", dict(Counter(v[0] for v in tip.values())))
moved = 0
for key in sorted(set(base) | set(tip)):
    if base.get(key) != tip.get(key):
        moved += 1
        b_status, b_diag = base.get(key, (None, []))
        t_status, t_diag = tip.get(key, (None, []))
        print(key, b_status, "->", t_status)
        for line in b_diag:
            if line not in t_diag:
                print("   -", line[:400])
        for line in t_diag:
            if line not in b_diag:
                print("   +", line[:400])
print("moved rows:", moved)
