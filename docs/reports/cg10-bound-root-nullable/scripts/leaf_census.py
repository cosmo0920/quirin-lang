#!/usr/bin/env python3
"""leaf_census.py RESOURCE_DIAGNOSTICS.json CHECKOUT -- read a saved audit.

Classifies every Unknown function's `unknown_alias` leaves by the text of the
origin line: `null-test` where that line null-tests the refused name (`if (r)`,
`!r`, `r == NULL`, `r != NULL`, `r &&`, `while (r)`), else `other`. Lists
the functions whose leaves are all of one class. The class is textual: it
sizes the population, and the parity stream decides it.
"""
import collections
import json
import pathlib
import re
import sys

ALIAS = re.compile(r"unresolved resource identity `([^`]+)`")
report = json.load(open(sys.argv[1]))
root = pathlib.Path(sys.argv[2])
lines = {}


def text(origin):
    path, _, line = (origin or "").rpartition(":")
    if path not in lines:
        file = root / path
        lines[path] = file.read_text(errors="replace").splitlines() if file.is_file() else []
    index = int(line or 0) - 1
    return lines[path][index] if 0 <= index < len(lines[path]) else ""


def null_test(line, name):
    n = re.escape(name)
    return bool(re.search(
        rf"!\s*{n}\b(?!\s*(->|\.|\[|\())|\b{n}\s*[=!]=\s*(NULL|0)\b|(NULL|0)\s*[=!]=\s*{n}\b"
        rf"|\b(if|while)\s*\(\s*(\w+\(\s*)?\(*{n}\s*(\)|&&|\|\|)|(&&|\|\|)\s*{n}\s*(\)|&&|\|\|)"
        rf"|\(\s*{n}\s*=[^=].*\)\s*!=\s*NULL", line))


status = collections.Counter()
leaves = collections.Counter()
functions = collections.defaultdict(set)
alias_only, null_only, first = [], [], []
for unit in report["units"]:
    for function in unit["functions"]:
        status[function["status"]] += 1
        if function["status"] != "Unknown":
            continue
        key = (unit["file"], function["function"])
        found = []
        for leaf in function.get("diagnostics", []):
            match = ALIAS.fullmatch(leaf["description"])
            if not match:
                found.append("not-alias")
                continue
            found.append("null-test" if null_test(text(leaf.get("origin")), match.group(1)) else "other-alias")
        leaves.update(found)
        for kind in set(found):
            functions[kind].add(key)
        if found and "not-alias" not in found:
            alias_only.append(key)
            if "null-test" in found:
                null_only.append((key, collections.Counter(found)))
print("rows", dict(status))
for kind in leaves:
    print(kind, "leaves", leaves[kind], "functions", len(functions[kind]))
print("Unknown functions with alias leaves only:", len(alias_only))
print("... at least one of them at a null test:")
for key, found in null_only:
    print("  ", *key, dict(found))
