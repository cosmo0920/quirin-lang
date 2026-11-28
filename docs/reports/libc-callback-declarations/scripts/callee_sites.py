# SPDX-License-Identifier: Apache-2.0
"""callee_sites.py DIAGNOSTICS -- LIBC-CALLBACK-DECLARATIONS: every row of a
`current` resource-diagnostics.json with a leaf naming `bsearch`, `qsort`,
`pthread_once`, `call_once` or `sigaction`, with its status and those leaves
(origin and description), as JSON on stdout. With `--text`, one line per row
and leaf instead."""
import json
import re
import sys

CALLEES = ("bsearch", "qsort", "pthread_once", "call_once", "sigaction")
NAMED = re.compile(r"`(" + "|".join(CALLEES) + r")`")


def rows_of(path):
    data = json.load(open(path))
    rows = []
    for unit in data["units"]:
        for row in unit.get("functions", []):
            leaves = [
                {"origin": d.get("origin"), "description": d["description"]}
                for d in row.get("diagnostics", [])
                if NAMED.search(d.get("description", ""))
            ]
            if leaves:
                rows.append({
                    "file": unit["file"].split("fluent-bit-clang-source/")[-1],
                    "function": row["function"],
                    "status": row.get("status"),
                    "leaf_count": len(row.get("diagnostics", [])),
                    "leaves": leaves,
                })
    rows.sort(key=lambda r: (r["file"], r["function"]))
    return rows


def main(argv):
    rows = rows_of(argv[1])
    if "--text" in argv:
        for r in rows:
            print(r["status"], r["leaf_count"], r["file"], r["function"])
            for leaf in r["leaves"]:
                print("    ", leaf["origin"], leaf["description"])
        return
    json.dump({"rows": rows}, sys.stdout, indent=1, sort_keys=True)
    print()


if __name__ == "__main__":
    main(sys.argv)
