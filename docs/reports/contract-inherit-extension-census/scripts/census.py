#!/usr/bin/env python3
"""CONTRACT-INHERIT extension census: which declared contracts are another
declared contract plus extra premise clauses (the shape a sound extension of
`contract inherit PARENT` would admit). Run from a tree holding providers/
and contract/: python3 inherit_census.py ROOT"""
import collections, glob, json, re, sys

root = sys.argv[1] if len(sys.argv) > 1 else "."
PREFIXES = ("flb_", "rd_", "mk_", "cfl_", "cio_", "ctr_", "cmt_", "_", "x", "os_")
recs, inherits = {}, {}
for path in sorted(glob.glob(f"{root}/**/*.qv", recursive=True)):
    text = re.sub(r"//[^\n]*", "", open(path, encoding="utf-8").read())
    for m in re.finditer(r"extern fn ([A-Za-z_]\w*)\s*\(([^)]*)\)\s*(?:->\s*([^\n{]*?))?\s*"
                         r"contract\s*(inherit\s+([\w:]+)\s*;|\{(.*?)\}\s*;)", text, re.S):
        name, params, ret, _tail, parent, body = m.groups()
        if parent:
            inherits[name] = parent
            continue
        names = [p.split(":")[0].strip() for p in params.split(",") if ":" in p]
        def norm(clause):
            for i, p in enumerate(names):
                clause = re.sub(r"\b" + re.escape(p) + r"\b", f"#{i}", clause)
            return re.sub(r"\s+", " ", clause)
        types = tuple(re.sub(r"\s+", "", p.split(":", 1)[1]) for p in params.split(",") if ":" in p)
        clauses = frozenset(norm(c.strip()) for c in (body or "").split(";") if c.strip())
        recs.setdefault(name, []).append({"types": types, "ret": (ret or "").strip(), "clauses": clauses})

def premise(clause):
    return clause.startswith("requires ") and not clause.startswith("requires resource_contract_v1")

flat = [(n, r) for n, rs in recs.items() for r in rs]
by_sig = collections.defaultdict(list)
for n, r in flat:
    by_sig[(r["types"], r["ret"])].append((n, r))
structural, families = 0, collections.Counter()
for group in by_sig.values():
    for a_name, a in group:
        for b_name, b in group:
            if a is not b and a["clauses"] < b["clauses"] and all(premise(c) for c in b["clauses"] - a["clauses"]):
                structural += 1
                families.update(re.match(r"requires (\w+)", c).group(1) for c in b["clauses"] - a["clauses"])
pairs = collections.Counter()
for child, cs in recs.items():
    for pre in PREFIXES:
        base = child[len(pre):]
        if child.startswith(pre) and base != child and base in recs:
            for c in cs:
                for p in recs[base]:
                    if (c["types"], c["ret"]) != (p["types"], p["ret"]):
                        pairs["signature differs"] += 1
                    elif c["clauses"] == p["clauses"]:
                        pairs["identical (plain inherit would do)"] += 1
                    elif p["clauses"] < c["clauses"] and all(premise(x) for x in c["clauses"] - p["clauses"]):
                        pairs["parent + extra premises only (extension candidate)"] += 1
                    else:
                        pairs["different clauses"] += 1
print(json.dumps({"contract_inherit_uses": len(inherits), "declared_contracts": len(flat),
                  "structural_premise_extension_pairs": structural,
                  "structural_extra_clause_families": dict(families.most_common()),
                  "name_linked_wrapper_pairs": dict(pairs)}, indent=1, sort_keys=True))
