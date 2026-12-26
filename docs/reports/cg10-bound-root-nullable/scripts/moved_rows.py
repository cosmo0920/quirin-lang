#!/usr/bin/env python3
"""moved_rows.py BEFORE.json AFTER.json -- compare two resource-diagnostics reports.

Prints the status totals, every function whose status moves, and every leaf
(origin, description) that is added or removed.
"""
import collections
import json
import sys


def load(path):
    rows = {}
    for unit in json.load(open(path))["units"]:
        for function in unit["functions"]:
            key = (unit["file"], function["function"])
            leaves = collections.Counter(
                (leaf.get("origin"), leaf["description"]) for leaf in function.get("diagnostics", []))
            assert key not in rows or rows[key] == (function["status"], leaves), key
            rows[key] = (function["status"], leaves)
    return rows


before, after = load(sys.argv[1]), load(sys.argv[2])
assert before.keys() == after.keys()
for name, rows in (("before", before), ("after", after)):
    print(name, dict(collections.Counter(status for status, _ in rows.values())),
          "leaves", sum(sum(leaves.values()) for _, leaves in rows.values()))
for key in sorted(before):
    (old, old_leaves), (new, new_leaves) = before[key], after[key]
    if (old, old_leaves) == (new, new_leaves):
        continue
    print(*key, f"{old} -> {new}", f"leaves {sum(old_leaves.values())} -> {sum(new_leaves.values())}")
    for sign, delta in (("-", old_leaves - new_leaves), ("+", new_leaves - old_leaves)):
        for (origin, text), count in sorted(delta.items(), key=str):
            print("  ", sign, origin, text, f"x{count}" if count > 1 else "")
