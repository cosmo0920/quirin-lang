#!/usr/bin/env python3
# compare.py BASE_DIR TIP_DIR -- card FQ-69: compare the rule 10q census at
# the base and tip binaries (scripts/census.sh outputs), per tree and mode:
# which top-level keys differ, the release tallies, every release row whose
# verdict or reasons moved, and the release rows the lifecycle reading lacks.
import collections, hashlib, json, sys
base, tip = sys.argv[1], sys.argv[2]
out = {"schema": "fq-69-census-compare/1", "trees": {}}
for tree in ["fixed", "previous", "system", "pin"]:
    for mode in ["plain", "lifecycle"]:
        b = json.load(open(f"{base}/{tree}.{mode}.json"))
        t = json.load(open(f"{tip}/{tree}.{mode}.json"))
        row = {
            "base_sha256": hashlib.sha256(open(f"{base}/{tree}.{mode}.json", "rb").read()).hexdigest(),
            "tip_sha256": hashlib.sha256(open(f"{tip}/{tree}.{mode}.json", "rb").read()).hexdigest(),
            "differing_keys": [k for k in b if b[k] != t[k]],
            "release_tally_base": b["tally"].get("release"),
            "release_tally_tip": t["tally"].get("release"),
            "sites_identical": b["sites"] == t["sites"],
        }
        moved = collections.Counter()
        reasons = collections.Counter()
        roots = collections.Counter()
        for x, y in zip(b["releases"], t["releases"]):
            assert (x["root"], x["line"], x["what"]) == (y["root"], y["line"], y["what"])
            if x != y:
                moved[f'{x["result"]["verdict"]} -> {y["result"]["verdict"]}'] += 1
                roots[x["root"]] += 1
                for r in y["unresolved"]:
                    if r not in x["unresolved"]:
                        reasons[r] += 1
        row["rows_changed"] = dict(moved)
        row["rows_changed_by_root"] = dict(roots)
        row["new_unresolved_reasons"] = dict(reasons)
        out["trees"][f"{tree}.{mode}"] = row
    p = json.load(open(f"{tip}/{tree}.plain.json"))
    l = json.load(open(f"{tip}/{tree}.lifecycle.json"))
    kp = {(r["root"], r["line"], r["what"]) for r in p["releases"]}
    kl = {(r["root"], r["line"], r["what"]) for r in l["releases"]}
    out["trees"][f"{tree}.plain_only_releases"] = sorted(f"{a}:{b}:{c}" for a, b, c in kp - kl)
json.dump(out, sys.stdout, indent=1, sort_keys=True)
print()
