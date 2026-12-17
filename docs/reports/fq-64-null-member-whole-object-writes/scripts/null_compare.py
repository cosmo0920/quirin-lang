#!/usr/bin/env python3
"""null_compare.py BASE_ROUTE_DIR TIP_ROUTE_DIR -- card FQ-64: compare the
null rows (`corpus-null.jsonl`) of two measured route directories by
(library, file, function) and report verdict moves, rows whose content
changed, and the fold sections (member/stable declarations, the sized
untyped whole-object writes) found in any JSON report of the route."""
import json, sys, glob, os, hashlib

def rows(d):
    out = {}
    paths = sorted(glob.glob(os.path.join(d, "**", "*-null.jsonl"), recursive=True))
    for p in paths:
        for line in open(p):
            line = line.strip()
            if not line:
                continue
            r = json.loads(line)
            key = (r.get("library"), r.get("file"), r.get("function"))
            out[key] = r
    return out, paths

def folds(d):
    found = {}
    for p in sorted(glob.glob(os.path.join(d, "**", "*-null.summary.json"), recursive=True)):
        if os.path.getsize(p) > 2_000_000_000:
            continue
        try:
            v = json.load(open(p))
        except Exception:
            continue
        stack = [v]
        while stack:
            x = stack.pop()
            if isinstance(x, dict):
                if "member_declarations" in x and "withdrawn" in x and "verdict_moves" in x:
                    found[p] = x
                    break
                stack.extend(x.values())
            elif isinstance(x, list):
                stack.extend(x[:50])
    return found

def verdict(r):
    n = r.get("null") or {}
    return n.get("verdict") if isinstance(n, dict) else r.get("verdict")

b, bp = rows(sys.argv[1]); t, tp = rows(sys.argv[2])
moves = {}
changed = []
for k in sorted(set(b) | set(t), key=str):
    if k not in b or k not in t:
        changed.append({"row": k, "only": "tip" if k not in b else "base"}); continue
    vb, vt = verdict(b[k]), verdict(t[k])
    if vb != vt:
        moves.setdefault(f"{vb} -> {vt}", []).append(list(k))
    elif json.dumps(b[k].get("null"), sort_keys=True) != json.dumps(t[k].get("null"), sort_keys=True):
        changed.append({"row": k, "content": True})
def tally(rs):
    c = {}
    for r in rs.values():
        c[verdict(r)] = c.get(verdict(r), 0) + 1
    return c
fb, ft = folds(sys.argv[1]), folds(sys.argv[2])
pick = lambda f: next(iter(f.values()), {})
sb, st = pick(fb), pick(ft)
print(json.dumps({
    "null_files": {"base": bp, "tip": tp},
    "rows": {"base": len(b), "tip": len(t)},
    "verdicts": {"base": tally(b), "tip": tally(t)},
    "moves": moves, "content_changed": changed[:50], "content_changed_count": len(changed),
    "fold_files": {"base": list(fb), "tip": list(ft)},
    "member_declarations_identical": sb.get("member_declarations") == st.get("member_declarations"),
    "stable_declarations_identical": sb.get("stable_declarations") == st.get("stable_declarations"),
    "withdrawn": {"base": sb.get("withdrawn"), "tip": st.get("withdrawn")},
    "member_declarations_tip": st.get("member_declarations"),
    "stable_declarations_tip": {k: {kk: vv for kk, vv in v.items() if kk != "failures"} for k, v in (st.get("stable_declarations") or {}).items()},
    "fold_keys_only_tip": sorted(set(st) - set(sb)),
    "untyped_whole_object_writes": st.get("untyped_whole_object_writes"),
}, indent=1, default=str))
