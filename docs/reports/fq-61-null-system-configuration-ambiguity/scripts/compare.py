import json, sys, collections, hashlib
root = sys.argv[1]
out = {}
for route in ("system", "slice"):
    sides = {}
    for side in ("base", "tip"):
        d = f"{root}/{side}/{route}"
        rows = [json.loads(l) for l in open(f"{d}/{route}-null.jsonl")]
        summ = json.load(open(f"{d}/{route}-null.summary.json"))
        rd = json.load(open(f"{d}/resource-diagnostics.json"))
        units = [(u.get("library"), u.get("file"), u.get("status"), [(f.get("function"), f.get("status")) for f in u.get("functions", [])]) for u in rd.get("units", [])]
        sides[side] = (rows, summ, units)
    def keyed(rows):
        seen = collections.Counter(); r = {}
        for row in rows:
            k = (row["library"], row["file"], row["function"]); seen[k] += 1
            r[k + (seen[k],)] = row
        return r
    b, t = keyed(sides["base"][0]), keyed(sides["tip"][0])
    moved = []; content = []
    for k in b:
        bv = (b[k].get("null") or {}).get("verdict"); tv = (t[k].get("null") or {}).get("verdict")
        if bv != tv: moved.append({"row": "::".join(map(str, k)), "base": bv, "tip": tv, "combined": [b[k].get("combined"), t[k].get("combined")]})
        elif b[k] != t[k]:
            bc = len((b[k].get("null") or {}).get("checks") or []); tc = len((t[k].get("null") or {}).get("checks") or [])
            added = [c for c in ((t[k].get("null") or {}).get("checks") or [])[bc:]]
            content.append({"row": "::".join(map(str, k)), "verdict": bv, "checks": [bc, tc],
                            "deps_changed": (b[k]["null"] or {}).get("contract_dependencies") != (t[k]["null"] or {}).get("contract_dependencies"),
                            "added": [(c.get("kind"), c.get("line"), c.get("outcome"), c.get("subject")) for c in added],
                            "proof_changes": [ (cb.get("id"), cb.get("outcome"), ct.get("outcome"), ct.get("proofs")) for cb, ct in zip((b[k]["null"] or {}).get("checks") or [], (t[k]["null"] or {}).get("checks") or []) if cb != ct]})
    tally = lambda rows: dict(collections.Counter((r.get("null") or {}).get("verdict") for r in rows))
    out[route] = {
        "rows": [len(b), len(t)], "keys_equal": sorted(b) == sorted(t),
        "null_verdicts": [tally(sides["base"][0]), tally(sides["tip"][0])],
        "custody_units_equal": sides["base"][2] == sides["tip"][2],
        "travel": [sides["base"][1]["fold"]["travel"], sides["tip"][1]["fold"]["travel"]],
        "fold_rows_changed": [sides["base"][1]["fold"]["rows_changed"], sides["tip"][1]["fold"]["rows_changed"]],
        "verdict_moves_in_fold": [sides["base"][1]["fold"]["verdict_moves"], sides["tip"][1]["fold"]["verdict_moves"]],
        "moved_rows": moved, "content_changed_rows": content,
    }
json.dump(out, sys.stdout, indent=1)
