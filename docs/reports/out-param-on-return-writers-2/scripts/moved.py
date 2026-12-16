#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card OUT-PARAM-ON-RETURN-WRITERS-2: compare two `quirin-audit current`
reports (before, after). Prints function totals, every function whose custody
verdict or diagnostics changed, and every source-review observation removed or
added, keyed by (unit, function, observation text)."""
import collections
import hashlib
import json
import sys


def load(path):
    data = json.load(open(path))
    funcs, obs, diags = {}, collections.Counter(), {}
    for unit in data["units"]:
        for name, row in unit["functions"].items():
            key = (unit["unit_label"], name)
            funcs[key] = row["verdict"]
            diags[key] = json.dumps(row.get("diagnostics", []), sort_keys=True)
            for item in row.get("source_observations", []):
                text = json.dumps(item, sort_keys=True)
                obs[(unit["unit_label"], name, text)] += 1
    return data, funcs, obs, diags


def main(before, after):
    bd, bf, bo, bg = load(before)
    ad, af, ao, ag = load(after)
    for label, d in (("before", bd), ("after", ad)):
        s = d["stats"]
        print(f"{label}: functions={s['function_count']} Safe={s['safe_functions']} "
              f"Pending={s['pending_functions']} Unknown={s['unknown_functions']} "
              f"sha256={hashlib.sha256(open(before if label == 'before' else after, 'rb').read()).hexdigest()}")
    print("observations:", sum(bo.values()), "->", sum(ao.values()))
    print("functions with an observation:", len({k[:2] for k in bo}), "->", len({k[:2] for k in ao}))
    moved = [k for k in sorted(set(bf) | set(af)) if bf.get(k) != af.get(k)]
    print("custody verdict moves:", len(moved))
    for k in moved:
        print("  ", k, bf.get(k), "->", af.get(k))
    dmoved = [k for k in sorted(set(bg) | set(ag)) if bg.get(k) != ag.get(k)]
    print("diagnostic changes:", len(dmoved))
    for k in dmoved:
        print("  ", k)
    removed = bo - ao
    added = ao - bo
    print("removed observations:", sum(removed.values()))
    for k, n in sorted(removed.items()):
        print("  -", k[0], k[1], n, json.loads(k[2]).get("message"))
    print("added observations:", sum(added.values()))
    for k, n in sorted(added.items()):
        print("  +", k[0], k[1], n, json.loads(k[2]).get("message"))
    rows_before = {k[:2] for k in bo}
    rows_after = {k[:2] for k in ao}
    cleared = sorted(rows_before - rows_after)
    print("source-review rows Unknown -> Safe:", len(cleared))
    for k in cleared:
        print("  ", k, "custody", af.get(k))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
