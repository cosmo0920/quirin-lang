#!/usr/bin/env python3
"""LIVE-ROUTES-REBASELINE step 2: re-pin the untracked live-route inputs.

Recomputes the SHA-256 of every pinned input under the inputs base and
rewrites only those digests in crates/quirin-audit-plugin-measure/inputs/
live.json and in the `inputs.untracked` entries of the four live evaluation
profiles (eight-home, twelve-home, fluent-bit-system, fluent-bit-tail-pause).
No route selection, profile, link map, source revision, tracked input or
baseline changes. The frozen cycle-19-fluent-bit profile keeps its pins (a
frozen profile never moves). Prints old -> new per input.

usage: repin.py REPOSITORY INPUTS_BASE
"""
import hashlib
import json
import sys
from pathlib import Path

LIVE = Path("crates/quirin-audit-plugin-measure/inputs/live.json")
PROFILES = ("eight-home", "twelve-home", "fluent-bit-system", "fluent-bit-tail-pause")


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main():
    repo, base = Path(sys.argv[1]), Path(sys.argv[2])
    changes = {}

    def repinned(relative, old):
        new = digest(base / relative)
        if old != new:
            changes.setdefault(relative, (old, new))
        return new

    live = json.loads((repo / LIVE).read_text(encoding="utf-8"))
    for route in live["routes"]:
        if route["kind"] == "pinned-corpus":
            for database in route["compile_databases"]:
                relative = f"{route['inputs_root']}/{database['path']}"
                database["sha256"] = repinned(relative, database["sha256"])
        else:
            database = route["compile_database"]
            database["sha256"] = repinned(database["path"], database["sha256"])
    (repo / LIVE).write_text(json.dumps(live, indent=2) + "\n", encoding="utf-8")
    for name in PROFILES:
        path = repo / "contract/evaluations" / name / "evaluation.json"
        record = json.loads(path.read_text(encoding="utf-8"))
        assert record["policy"]["kind"] == "live", name
        for entry in record["inputs"]["untracked"]:
            if entry["sha256"] is not None:
                entry["sha256"] = repinned(entry["path"], entry["sha256"])
        path.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
    for relative, (old, new) in sorted(changes.items()):
        print(f"{relative}: {old} -> {new}")


if __name__ == "__main__":
    main()
