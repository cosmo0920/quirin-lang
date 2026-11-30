#!/usr/bin/env python3
"""parity.py BASE_RUN TIP_RUN -- phase 3's base vs tip parity.

Phase 2's parity.py without the condvar census (no item of this card
reaches it), plus the null projection of both fluent-bit-system routes
(`system-null.jsonl`): every line compared whole after replacing each side
tree's path and the one proof label the `__errno_location` move changes
(`c11-7.5p2-errno:` at base, `declared-result:` at the tip), with the label's
count on each side and every line that still differs. Prints one JSON
summary."""
import collections
import hashlib
import json
import re
import sys
from pathlib import Path

ERRNO_BASE = b"c11-7.5p2-errno:__errno_location"
ERRNO_TIP = b"declared-result:__errno_location"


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


def verdicts(lines):
    out = collections.Counter()
    for line in lines:
        try:
            row = json.loads(line)
        except ValueError:
            continue
        verdict = row.get("verdict") or row.get("null", {}).get("verdict") if isinstance(row, dict) else None
        out[str(verdict)] += 1
    return dict(sorted(out.items()))


def null(base, tip):
    a, b = norm(base), norm(tip)
    a_mapped = a.replace(ERRNO_BASE, ERRNO_TIP)
    al, bl = a_mapped.splitlines(), b.splitlines()
    differing = [i for i, (x, y) in enumerate(zip(al, bl)) if x != y]
    return {
        "lines_base": len(al), "lines_tip": len(bl),
        "label_base": a.count(ERRNO_BASE), "label_tip_declared": b.count(ERRNO_TIP),
        "label_base_declared": a.count(ERRNO_TIP), "label_tip_old": b.count(ERRNO_BASE),
        "identical_after_label": a_mapped == b,
        "differing_lines": len(differing) + abs(len(al) - len(bl)),
        "first_differing": [{"line": i, "base": al[i][:600].decode(errors="replace"),
                             "tip": bl[i][:600].decode(errors="replace")} for i in differing[:5]],
        "verdicts_base": verdicts(al), "verdicts_tip": verdicts(bl),
        "sha256_base": hashlib.sha256(a).hexdigest(),
        "sha256_tip": hashlib.sha256(b).hexdigest(),
    }


def loops(path):
    data = norm(path)
    outcomes = collections.Counter()
    for line in data.decode().splitlines():
        for loop in json.loads(line).get("loops", []):
            bound = loop.get("list_bound")
            if bound:
                outcomes[bound.get("refusal") or "bounded"] += 1
    return data, dict(sorted(outcomes.items()))


def main():
    base, tip = Path(sys.argv[1]), Path(sys.argv[2])
    out = {
        "opt_in_current": route(base / "opt-in/resource-diagnostics.json",
                                tip / "opt-in/resource-diagnostics.json"),
        "system": route(base / "system/resource-diagnostics.json",
                        tip / "system/resource-diagnostics.json"),
        "system_loops": route(base / "system-loops/resource-diagnostics.json",
                              tip / "system-loops/resource-diagnostics.json"),
    }
    out["system"]["null"] = null(base / "system/system-null.jsonl", tip / "system/system-null.jsonl")
    out["system_loops"]["null"] = null(base / "system-loops/system-null.jsonl",
                                       tip / "system-loops/system-null.jsonl")
    a, oa = loops(base / "system-loops/system-loops.jsonl")
    b, ob = loops(tip / "system-loops/system-loops.jsonl")
    out["system_loops"]["loop_rows"] = {
        "identical_after_tree_path": a == b,
        "sha256_base": hashlib.sha256(a).hexdigest(),
        "sha256_tip": hashlib.sha256(b).hexdigest(),
        "list_outcomes_base": oa, "list_outcomes_tip": ob,
    }
    print(json.dumps(out, indent=1))


main()
