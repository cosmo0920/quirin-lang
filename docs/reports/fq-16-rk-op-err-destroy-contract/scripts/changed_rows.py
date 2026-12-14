#!/usr/bin/env python3
# Copied unchanged by card FQ-16 from FL-03.
"""changed_rows.py BASE.json TIP.json -- card FL-03: every row of two opt-in
`current` reports whose status, diagnostics or contract dependencies differ
(rows keyed as moved.py keys them; side-tree paths elsewhere in a row are
ignored), with the diagnostics removed and added and both dependency lists."""
import collections
import json
import sys


def load(path):
    data = json.load(open(path))
    rows, units = {}, collections.Counter()
    for unit in data["units"]:
        units[unit["file"]] += 1
        file = unit["file"] if units[unit["file"]] == 1 else f'{unit["file"]}#{units[unit["file"]]}'
        seen = collections.Counter()
        for fn in unit["functions"]:
            seen[fn["function"]] += 1
            rows[(file, fn["function"], seen[fn["function"]])] = fn
    return rows


def key(fn):
    return (fn["status"], json.dumps(fn.get("diagnostics"), sort_keys=True),
            json.dumps(fn.get("contract_dependencies"), sort_keys=True))


def main():
    rb, rt = load(sys.argv[1]), load(sys.argv[2])
    print(len(rb), len(rt), set(rb) ^ set(rt))
    for k in sorted(rb):
        if key(rb[k]) != key(rt[k]):
            a = collections.Counter(d["description"] for d in rb[k]["diagnostics"])
            b = collections.Counter(d["description"] for d in rt[k]["diagnostics"])
            print(k, rb[k]["status"], "->", rt[k]["status"])
            print("  removed", sorted((a - b).elements()))
            print("  added", sorted((b - a).elements()))
            print("  deps base", rb[k].get("contract_dependencies", {}).get("declarations"),
                  "tip", rt[k].get("contract_dependencies", {}).get("declarations"))


if __name__ == "__main__":
    main()
