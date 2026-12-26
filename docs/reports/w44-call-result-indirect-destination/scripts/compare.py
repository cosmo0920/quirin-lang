#!/usr/bin/env python3
"""Compare two `current` reports of the same units: every function whose
status or diagnostics differ. Usage: compare.py BEFORE.json AFTER.json SOURCE_ROOT"""
import collections
import json
import pathlib
import re
import sys


def rows(path):
    table = {}
    for unit in json.load(open(path, encoding="utf-8"))["units"]:
        for function in unit["functions"]:
            leaves = collections.Counter(
                (g.get("origin") or "?", g["description"]) for g in function["diagnostics"])
            table[(unit["file"], function["function"])] = (function["status"], leaves)
    return table


def line_of(root, file, name):
    text = (pathlib.Path(root) / file).read_text(errors="replace").split("\n")
    for number, line in enumerate(text, 1):
        if re.search(r"\b" + re.escape(name) + r"\s*\(", line) and not line.startswith((" ", "\t", "/", "*", "#")):
            tail = " ".join(text[number - 1:number + 14])
            if "{" in tail.split(";")[0]:
                return number
    return 0


before, after = rows(sys.argv[1]), rows(sys.argv[2])
print("functions", len(before), len(after), "same set", before.keys() == after.keys())
for side, table in (("before", before), ("after", after)):
    print(side, dict(sorted(collections.Counter(s for s, _ in table.values()).items())))
moved = changed = 0
for key in sorted(before.keys() & after.keys()):
    (s0, d0), (s1, d1) = before[key], after[key]
    if (s0, d0) == (s1, d1):
        continue
    moved += s0 != s1
    changed += s0 == s1
    where = f"{key[0]}:{line_of(sys.argv[3], *key)}"
    print(f"{'MOVED' if s0 != s1 else 'LEAVES'} {where} {key[1]}: {s0} -> {s1}")
    for (origin, text), count in sorted((d0 - d1).items()):
        print(f"    - {count}x {origin} {text}")
    for (origin, text), count in sorted((d1 - d0).items()):
        print(f"    + {count}x {origin} {text}")
print("status moved", moved, "| diagnostics only", changed)
