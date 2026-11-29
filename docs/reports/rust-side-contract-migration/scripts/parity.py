#!/usr/bin/env python3
"""parity.py BASE_RUN TIP_RUN -- base vs tip parity for the moved item.

For the condvar census (plain.json, lifecycle.json): byte comparison after
replacing each side tree's own path (`private/m/side-NAME/`) with `TREE/`
(the lifecycle output records the module path it read). For the opt-in
(`opt-in-2` on the base, whose first attempt was refused, else `opt-in`) and
system routes' resource-diagnostics.json: every function row keyed by unit
file, function and occurrence, with its status; the moved rows and the
status totals. Prints one JSON summary."""
import collections
import hashlib
import json
import re
import sys
from pathlib import Path


def norm(path):
    data = Path(path).read_bytes()
    return re.sub(rb"private/m/side-[a-z]+/", b"TREE/", data)


def rows(path):
    data = json.load(open(path))
    out = {}
    for unit in data["units"]:
        seen = collections.Counter()
        for function in unit["functions"]:
            seen[function["function"]] += 1
            out[(unit["file"], function["function"], seen[function["function"]])] = function["status"]
    return out


def route(base, tip):
    b, t = rows(base), rows(tip)
    moved = [{"row": list(k), "base": b.get(k, "absent"), "tip": t.get(k, "absent")}
             for k in sorted(set(b) | set(t)) if b.get(k) != t.get(k)]
    return {"rows_base": len(b), "rows_tip": len(t),
            "totals_base": dict(sorted(collections.Counter(b.values()).items())),
            "totals_tip": dict(sorted(collections.Counter(t.values()).items())),
            "moved": moved}


def main():
    base, tip = Path(sys.argv[1]), Path(sys.argv[2])
    out = {"condvar": {}}
    for name in ("plain.json", "lifecycle.json"):
        a, b = norm(base / "condvar" / name), norm(tip / "condvar" / name)
        out["condvar"][name] = {"identical_after_tree_path": a == b,
                                "sha256_base": hashlib.sha256(a).hexdigest(),
                                "sha256_tip": hashlib.sha256(b).hexdigest(),
                                "bytes": len(a)}
    base_optin = base / "opt-in-2" if (base / "opt-in-2").exists() else base / "opt-in"
    tip_optin = tip / "opt-in-2" if (tip / "opt-in-2").exists() else tip / "opt-in"
    out["opt_in_current"] = route(base_optin / "resource-diagnostics.json", tip_optin / "resource-diagnostics.json")
    out["system"] = route(base / "system/resource-diagnostics.json", tip / "system/resource-diagnostics.json")
    print(json.dumps(out, indent=1))


main()
