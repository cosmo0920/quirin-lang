#!/usr/bin/env python3
"""totals.py WORKTREE -- MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL: the
measurement summary (totals per run and route, exits, report and binary
SHA-256 digests) from private/m/run-*/, as one JSON document."""
import hashlib
import json
import os
import sys

root = sys.argv[1]


def sha(path):
    return hashlib.sha256(open(path, "rb").read()).hexdigest()


out = {
    "card": "MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL",
    "fluent_bit": "046accf6",
    "revisions": {
        "base": "49f268f62",
        "merged": "96c31c041",
        "tip1": "7a5a688bd (first tip, never handed back)",
        "tip2": "279053371",
    },
    "runs": {},
}
for run in ["base", "merged", "tip1", "tip2"]:
    for route in ["system", "optin"]:
        base = os.path.join(root, "private/m", f"run-{run}")
        path = os.path.join(base, route, "resource-diagnostics.json")
        if not os.path.exists(path):
            continue
        data = json.load(open(path))
        totals = {}
        for unit in data["units"]:
            for function in unit["functions"]:
                totals[function["status"]] = totals.get(function["status"], 0) + 1
        out["runs"][f"{run}/{route}"] = {
            "exit": open(os.path.join(base, route, "exit")).read().strip(),
            "totals": totals,
            "report_sha256": sha(path),
            "binary_sha256": open(os.path.join(base, "binary.sha256")).read().split()[0],
        }
print(json.dumps(out, indent=1))
