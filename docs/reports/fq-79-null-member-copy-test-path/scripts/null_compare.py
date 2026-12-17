#!/usr/bin/env python3
"""null_compare.py BASE_DIR TIP_DIR -- card FQ-79 (adapted from FQ-64's):
compare the null rows (`slice-null.jsonl`) of two route directories by
(library, file, function, configuration) and report verdict moves, rows
whose null content changed (with the checks that moved), the verdict tallies,
and the rule 14z caller checks of the named functions."""
import collections
import json
import os
import sys

NAMED = ("flb_input_pre_run_all", "flb_input_exit_all")


def rows(directory):
    out = collections.OrderedDict()
    path = os.path.join(directory, "slice-null.jsonl")
    with open(path) as handle:
        for line in handle:
            line = line.strip()
            if not line:
                continue
            row = json.loads(line)
            key = (row.get("library"), row.get("file"), row.get("function"),
                   row.get("configuration") or row.get("unit") or "")
            if key in out:
                key = key + (len([k for k in out if k[:4] == key]),)
            out[key] = row
    return out


def null_of(row):
    value = row.get("null")
    return value if isinstance(value, dict) else row


def verdict(row):
    return null_of(row).get("verdict")


def checks(row):
    return {(c.get("kind"), c.get("subject"), c.get("line")): c.get("outcome")
            for c in null_of(row).get("checks", [])}


base, tip = rows(sys.argv[1]), rows(sys.argv[2])
moves, changed = {}, []
for key in sorted(set(base) | set(tip), key=str):
    if key not in base or key not in tip:
        changed.append({"row": key, "only": "tip" if key not in base else "base"})
        continue
    before, after = verdict(base[key]), verdict(tip[key])
    if before != after:
        moves.setdefault(f"{before} -> {after}", []).append(list(key))
    b, t = null_of(base[key]), null_of(tip[key])
    if json.dumps(b, sort_keys=True) != json.dumps(t, sort_keys=True):
        cb, ct = checks(base[key]), checks(tip[key])
        moved = [{"check": list(k), "base": cb.get(k), "tip": ct.get(k)}
                 for k in sorted(set(cb) | set(ct), key=str) if cb.get(k) != ct.get(k)]
        changed.append({"row": list(key), "verdict": [before, after], "checks": moved,
                        "scope": [b.get("scope"), t.get("scope")]
                        if b.get("scope") != t.get("scope") else None})


def tally(table):
    return dict(collections.Counter(verdict(r) for r in table.values()))


named = {}
for key, row in tip.items():
    if key[2] in NAMED:
        named[" ".join(map(str, key))] = {
            "base_verdict": verdict(base.get(key, {})) if key in base else None,
            "tip_verdict": verdict(row),
            "tip_candidates": [c.get("subject") for c in null_of(row).get("checks", [])
                               if c.get("outcome") == "candidate"],
            "scope_checks": [
                {"subject": c.get("subject"), "base": checks(base[key]).get(
                    (c.get("kind"), c.get("subject"), c.get("line"))), "tip": c.get("outcome")}
                for c in null_of(row).get("checks", []) if c.get("kind") == "call-precondition"],
        }
print(json.dumps({
    "rows": {"base": len(base), "tip": len(tip)},
    "verdicts": {"base": tally(base), "tip": tally(tip)},
    "moves": moves,
    "content_changed_count": len(changed),
    "content_changed": changed,
    "named": named,
}, indent=1, default=str))
