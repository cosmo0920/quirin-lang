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
        "verdicts_base": verdicts(al), "verdicts_tip": verdicts(bl),
        "sha256_base": hashlib.sha256(a).hexdigest(),
        "sha256_tip": hashlib.sha256(b).hexdigest(),
    }


IDENTITY_FIELDS = ("hypothesis_context", "hypothesis_graph", "hypothesis_graph_sha256", "identity")


def map_label(value):
    if isinstance(value, str):
        return value.replace(ERRNO_BASE.decode(), ERRNO_TIP.decode())
    if isinstance(value, list):
        return [map_label(v) for v in value]
    if isinstance(value, dict):
        return {k: map_label(v) for k, v in value.items()}
    return value


def null_rows(path):
    out = {}
    seen = collections.Counter()
    for line in norm(path).decode().splitlines():
        row = json.loads(line)
        key = (row.get("file"), row.get("function"))
        seen[key] += 1
        out[key + (seen[key],)] = row
    return out


def null_semantic(base, tip):
    """Every null row compared field by field with the run identities
    (`IDENTITY_FIELDS`: digests of the contract environment, which the new
    modules change) set aside and the one errno label mapped; plus each
    field that still differs, counted, with the verdict moves listed."""
    b, t = null_rows(base), null_rows(tip)
    fields = collections.Counter()
    moved = []
    examples = {}
    for key in sorted(set(b) | set(t), key=str):
        x, y = b.get(key), t.get(key)
        if x is None or y is None:
            moved.append({"row": list(key), "base": x and "present", "tip": y and "present"})
            continue
        for field in ("combined", "custody"):
            if x.get(field) != y.get(field):
                moved.append({"row": list(key), "field": field, "base": x.get(field), "tip": y.get(field)})
        if (x.get("null") or {}).get("verdict") != (y.get("null") or {}).get("verdict"):
            moved.append({"row": list(key), "field": "null.verdict",
                          "base": x["null"].get("verdict"), "tip": y["null"].get("verdict")})
        for field in sorted(set(x) | set(y)):
            if field in IDENTITY_FIELDS:
                continue
            if field == "null":
                for sub in sorted(set(x["null"]) | set(y["null"])):
                    if map_label(x["null"].get(sub)) != y["null"].get(sub):
                        fields["null." + sub] += 1
                        examples.setdefault("null." + sub, {
                            "row": list(key), "base": str(x["null"].get(sub))[:400],
                            "tip": str(y["null"].get(sub))[:400]})
            elif map_label(x.get(field)) != y.get(field):
                fields[field] += 1
                examples.setdefault(field, {"row": list(key), "base": str(x.get(field))[:400],
                                            "tip": str(y.get(field))[:400]})
    verdicts = lambda rows: dict(sorted(collections.Counter(
        (r.get("null") or {}).get("verdict") for r in rows.values()).items()))
    return {"rows_base": len(b), "rows_tip": len(t),
            "null_verdicts_base": verdicts(b), "null_verdicts_tip": verdicts(t),
            "moved": moved, "differing_fields_after_label": dict(fields),
            "examples": examples}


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
    out["system"]["null_rows"] = null_semantic(base / "system/system-null.jsonl",
                                               tip / "system/system-null.jsonl")
    out["system_loops"]["null"] = null(base / "system-loops/system-null.jsonl",
                                       tip / "system-loops/system-null.jsonl")
    out["system_loops"]["null_rows"] = null_semantic(base / "system-loops/system-null.jsonl",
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
