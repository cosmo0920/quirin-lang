"""rows.py A B: compare every function row of two full runs: verdict (status) and diagnostics."""
import collections, json, sys
def rows(p):
    out = collections.defaultdict(list)
    for u in json.load(open(p))["units"]:
        for f in u["functions"]:
            out[u["library"], u["file"], f["function"]].append((f["status"], json.dumps(f["diagnostics"], sort_keys=True)))
    return out
a, b = rows(sys.argv[1]), rows(sys.argv[2])
for name, r in (("A", a), ("B", b)):
    print(name, sum(map(len, r.values())), collections.Counter(s for v in r.values() for s, _ in v))
print("only A", len(a.keys() - b.keys()), "only B", len(b.keys() - a.keys()))
moved = [k for k in sorted(a.keys() & b.keys()) if a[k] != b[k]]
print("moved", len(moved), collections.Counter(k[:2] for k in moved))
for k in moved[:40]: print(k, [s for s, _ in a[k]], "->", [s for s, _ in b[k]])
