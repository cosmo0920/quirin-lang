#!/usr/bin/env python3
"""gate_summary.py RAW OUT -- a compact summary of a gate_scope gate.json
(the raw file stays in private/; its SHA-256 is recorded)."""
import hashlib
import json
import sys

raw = open(sys.argv[1], "rb").read()
gate = json.loads(raw)
steps = []
for step in gate["steps"]:
    steps.append({key: step[key] for key in ("name", "exit", "seconds", "counts") if key in step})
out = {
    "note": "K2-BUILTIN-BIT-COUNTS remainder scoped card gate (compact summary of private/gate/gate.json)",
    "raw_sha256": hashlib.sha256(raw).hexdigest(),
    "base": gate["base"],
    "head": gate["head"],
    "ok": gate["ok"],
    "started": gate.get("started"),
    "finished": gate.get("finished"),
    "steps": steps,
}
with open(sys.argv[2], "w") as handle:
    json.dump(out, handle, indent=1)
    handle.write("\n")
print(json.dumps(out)[:2000])
