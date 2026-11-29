#!/usr/bin/env python3
"""rows.py REPORT [NAME...] -- W45-FB-BACKLOG-CIO-RETURN-CODES: a `current`
report's status totals and, for each named function (default: every row with
a leaf naming cio_chunk_lock, cio_error_get, cio_chunk_get_real_size or
cio_chunk_up_force), its unit, status and leaves by line, as JSON."""
import collections
import json
import sys

TARGETS = ("cio_chunk_lock", "cio_error_get", "cio_chunk_get_real_size", "cio_chunk_up_force")


def main() -> int:
    data = json.load(open(sys.argv[1]))
    names = set(sys.argv[2:])
    totals = collections.Counter()
    rows = []
    for unit in data["units"]:
        for function in unit.get("functions", []):
            totals[function["status"]] += 1
            leaves = [(d.get("line"), d["description"]) for d in function.get("diagnostics", [])]
            if function["function"] in names or (
                not names and any(t in text for _, text in leaves for t in TARGETS)
            ):
                rows.append({"file": unit["file"], "function": function["function"],
                             "status": function["status"],
                             "leaves": [f"{line}: {text}" for line, text in leaves]})
    print(json.dumps({"totals": dict(sorted(totals.items())), "rows": rows}, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
