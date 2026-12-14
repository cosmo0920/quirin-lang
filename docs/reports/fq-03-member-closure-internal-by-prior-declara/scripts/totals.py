#!/usr/bin/env python3
"""totals.py WORKTREE -- MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION (copied from MEMBER-CLOSURE-DEFINITION-IDENTITY, revisions changed): the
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
    "card": "MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION",
    "fluent_bit": "046accf6",
    "revisions": {
        "base": "56f0bf31b",
        "tip": "1270f18bf",
    },
    "runs": {},
}
for run in ["base", "tip"]:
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
