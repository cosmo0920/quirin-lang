#!/usr/bin/env python3
"""LIVE-ROUTES-REBASELINE: a compile database's census in the shape of
docs/reports/remaining-g01/compile-database-ambiguity.json (records, distinct
files, files with more than one configuration, and the C files under each
audited source root), to compare a fresh preparation with the recorded one.

usage: census.py DATABASE SOURCE_PREFIX
"""
import collections
import json
import sys

ROOTS = ("lib/cmetrics/src/", "lib/ctraces/src/", "lib/librdkafka-2.15.0/src",
         "lib/chunkio/src", "src/flb_input_chunk.c")


def main():
    entries = json.load(open(sys.argv[1], encoding="utf-8"))
    prefix = sys.argv[2].rstrip("/") + "/"
    configurations = collections.defaultdict(set)
    for entry in entries:
        command = entry.get("command") or " ".join(entry.get("arguments", []))
        configurations[entry["file"].replace(prefix, "")].add((entry["directory"], command))
    multi = [f for f, c in configurations.items() if len(c) > 1]
    print(json.dumps({
        "records": len(entries),
        "files": len(configurations),
        "files_with_multiple_configurations": len(multi),
        "max_configurations_for_one_file": max(len(c) for c in configurations.values()),
        "audited_source_roots": {root: sum(1 for f in configurations
                                           if f.startswith(root) and f.endswith(".c"))
                                 for root in ROOTS},
    }, indent=1))


if __name__ == "__main__":
    main()
