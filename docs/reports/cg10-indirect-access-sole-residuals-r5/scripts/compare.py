#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""compare.py BASE TIP [SAVED]: moved rows, removed and added diagnostics, and
the functions the access refusal alone blocks. With SAVED, the same units of an
older report are ranked beside BASE."""
import collections
import json
import sys

M = "indirect memory access is outside the resource projection"


def rows(path):
    out = {}
    for unit in json.load(open(path))["units"]:
        for f in unit["functions"]:
            out[unit["library"], unit["file"], f["function"]] = f
    return out


def diags(f):
    return collections.Counter(
        (d.get("kind"), d.get("description"), d.get("origin") or d.get("line")) if not isinstance(d.get("origin"), dict)
        else (d.get("kind"), d.get("description"), json.dumps(d["origin"], sort_keys=True)) for d in f["diagnostics"])


def sole(table):
    return {k for k, f in table.items() if f["status"] == "Unknown" and f["diagnostics"]
            and all(M in d["description"] for d in f["diagnostics"])}


base, tip = rows(sys.argv[1]), rows(sys.argv[2])
for name, t in (("base", base), ("tip", tip)):
    print(name, len(t), dict(collections.Counter(f["status"] for f in t.values())), "sole", len(sole(t)))
print("only one side:", sorted(set(base) ^ set(tip)))
gone = added = 0
for key in sorted(set(base) & set(tip)):
    b, t = base[key], tip[key]
    db, dt = diags(b), diags(t)
    minus, plus = db - dt, dt - db
    gone += sum(minus.values())
    added += sum(plus.values())
    if b["status"] != t["status"] or minus or plus:
        print(b["status"], "->", t["status"], *key[1:])
        for sign, c in (("-", minus), ("+", plus)):
            for d in sorted(c, key=str):
                print("   ", sign, d[1][:110], d[2])
print("diagnostics gone", gone, "added", added)
if len(sys.argv) > 3:
    saved = {k: f for k, f in rows(sys.argv[3]).items() if k in base}
    a, b = sole(saved), sole(base)
    print("saved sole", len(a), "base sole", len(b), "left", len(a - b), "entered", len(b - a))
    for k in sorted(a - b):
        print("  left", *k, base[k]["status"])
    for k in sorted(b - a):
        print("  entered", *k)
