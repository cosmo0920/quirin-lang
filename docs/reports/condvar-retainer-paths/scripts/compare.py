"""Compare two readings of one database made by read.sh, and write every moved
row: compare.py BASE_DIR TIP_DIR DB OUT.json (the source prefix is cut)."""
import collections
import json
import sys

base_dir, tip_dir, db, out = sys.argv[1:5]


def load(directory, kind):
    with open(f"{directory}/{db}.{kind}.json", encoding="utf-8") as handle:
        text = handle.read()
    root = f"private/fb-{db}/fluent-bit-clang-source/"
    prefix = text[: text.find(root)].rsplit('"', 1)[-1].rsplit(" ", 1)[-1] + root
    return json.loads(text.replace(prefix, ""))


def split(site):
    """A site's name, its decision and its reasons."""
    name, _, verdict = site.partition("] ")
    return name + "]", verdict.split(" ", 1)[0], verdict


a, b = load(base_dir, "census"), load(tip_dir, "census")
pa, pb = load(base_dir, "prepass"), load(tip_dir, "prepass")
result = {"database": db, "files": b["files"], "sites": len(b["sites"])}
sa = collections.Counter(split(s)[:2] for s in a["sites"])
sb = collections.Counter(split(s)[:2] for s in b["sites"])
result["site_decisions_gone"] = sorted(map(list, (sa - sb).elements()))
result["site_decisions_new"] = sorted(map(list, (sb - sa).elements()))
result["site_reasons_moved"] = [
    [split(x)[2], y] for x, y in zip(a["sites"], b["sites"]) if x != y
]
for key in ("thread_sync_pairs", "loop_owner_pairs"):
    left, right = ({tuple(p) for p in p_[key]} for p_ in (pa, pb))
    result[key] = {"base": len(left), "tip": len(right),
                   "gone": sorted(left - right), "new": sorted(right - left)}
ra, rb = a["releases"], b["releases"]
result["releases"] = {
    "base": collections.Counter(r["verdict"] for r in ra.values()),
    "tip": collections.Counter(r["verdict"] for r in rb.values()),
    "rows_gone": sorted(ra.keys() - rb.keys()), "rows_new": sorted(rb.keys() - ra.keys()),
}
result["releases_moved"] = {
    k: [ra[k]["verdict"], rb[k]["verdict"], rb[k]["detail"][:600]]
    for k in sorted(ra.keys() & rb.keys()) if ra[k]["verdict"] != rb[k]["verdict"]
}
result["cuts_equal"] = a["cuts"] == b["cuts"]
result["path_cuts"] = [pa["path_cuts"], pb["path_cuts"]]
with open(out, "w", encoding="utf-8") as handle:
    json.dump(result, handle, indent=1, sort_keys=True)
    handle.write("\n")
print(db, "sites", len(a["sites"]), len(b["sites"]), "decisions moved", len(result["site_decisions_new"]),
      "pairs", {k: (len(result[k]["gone"]), len(result[k]["new"])) for k in ("thread_sync_pairs", "loop_owner_pairs")},
      "releases", dict(result["releases"]["base"]), dict(result["releases"]["tip"]), "moved", len(result["releases_moved"]),
      "cuts equal", result["cuts_equal"], "seconds", a["seconds"], b["seconds"])
