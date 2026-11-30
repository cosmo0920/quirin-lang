#!/usr/bin/env python3
"""parity.py BASE_RUN TIP_RUN -- phase 2's base vs tip parity.

Phase 1's parity.py (condvar census bytes after the side-tree path; the
opt-in and system routes' function rows and statuses), plus the
fluent-bit-system route with rules 44/48 selected (`system-loops/`): its
function rows and statuses, and its loop-measure JSON lines compared whole
(every loop, every `list_bound` and `frame_library`) after replacing each side
tree's path, with the list-length outcome tally and the bounded loops that
call a declared library function. Prints one JSON summary."""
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


def loops(path):
    data = norm(path)
    outcomes = collections.Counter()
    library = collections.Counter()
    for line in data.decode().splitlines():
        for loop in json.loads(line).get("loops", []):
            bound = loop.get("list_bound")
            if not bound:
                continue
            outcomes[bound.get("refusal") or "bounded"] += 1
            if bound.get("bound") and bound["bound"].get("frame_library"):
                library[",".join(bound["bound"]["frame_library"])] += 1
    return data, dict(sorted(outcomes.items())), dict(sorted(library.items()))


def main():
    base, tip = Path(sys.argv[1]), Path(sys.argv[2])
    out = {"condvar": {}}
    for name in ("plain.json", "lifecycle.json"):
        a, b = norm(base / "condvar" / name), norm(tip / "condvar" / name)
        out["condvar"][name] = {"identical_after_tree_path": a == b,
                                "sha256_base": hashlib.sha256(a).hexdigest(),
                                "sha256_tip": hashlib.sha256(b).hexdigest(),
                                "bytes": len(a)}
    out["opt_in_current"] = route(base / "opt-in/resource-diagnostics.json",
                                  tip / "opt-in/resource-diagnostics.json")
    out["system"] = route(base / "system/resource-diagnostics.json",
                          tip / "system/resource-diagnostics.json")
    out["system_loops"] = route(base / "system-loops/resource-diagnostics.json",
                                tip / "system-loops/resource-diagnostics.json")
    a, oa, la = loops(base / "system-loops/system-loops.jsonl")
    b, ob, lb = loops(tip / "system-loops/system-loops.jsonl")
    out["system_loops"]["loop_rows"] = {
        "identical_after_tree_path": a == b,
        "sha256_base": hashlib.sha256(a).hexdigest(),
        "sha256_tip": hashlib.sha256(b).hexdigest(),
        "bytes": len(a),
        "list_outcomes_base": oa, "list_outcomes_tip": ob,
        "bounded_with_library_base": la, "bounded_with_library_tip": lb,
    }
    print(json.dumps(out, indent=1))


main()
