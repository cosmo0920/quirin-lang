#!/usr/bin/env python3
"""Card AUDIT-WALL-TIME-MEASURE: compare the report artifacts of audit runs.

    compare_runs.py OUT.json RUN_DIR...

Each RUN_DIR holds one run's `resource-diagnostics*.json` and, when written,
`monkey-source.json`. Against the first run, every other run's artifacts are
classified byte-identical / differing / missing; for a differing JSON file
the differing JSON paths are listed (with each run's own directory replaced
by RUN so output paths do not count). Also records each run's timed wall
seconds and, for a checkpointed run, `checkpoint-run.json`'s decisions.
"""

import json
import sys
from pathlib import Path


def leaves(a, b, path=""):
    if isinstance(a, dict) and isinstance(b, dict):
        out = []
        for key in sorted(set(a) | set(b)):
            out += leaves(a.get(key), b.get(key), f"{path}.{key}")
        return out
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        out = []
        for index, (x, y) in enumerate(zip(a, b)):
            out += leaves(x, y, f"{path}[{index}]")
        return out
    return [] if a == b else [path]


def artifacts(run: Path) -> dict:
    return {p.name: p for p in sorted(run.glob("*.json"))
            if p.name.startswith(("resource-diagnostics", "monkey-source"))}


def main() -> int:
    out, runs = Path(sys.argv[1]), [Path(p).resolve() for p in sys.argv[2:]]
    base = runs[0]
    base_files = artifacts(base)
    document = {"base": str(base), "runs": {}}
    for run in runs:
        record = {}
        timed = run / "run.json"
        if timed.exists():
            record["wall_seconds"] = json.loads(timed.read_text())["wall_seconds"]
        files = artifacts(run)
        record["identical"], record["differing"] = [], {}
        record["missing"] = sorted(set(base_files) - set(files))
        record["extra"] = sorted(set(files) - set(base_files))
        for name in sorted(set(base_files) & set(files)):
            a = base_files[name].read_bytes().replace(str(base).encode(), b"RUN")
            b = files[name].read_bytes().replace(str(run).encode(), b"RUN")
            if a == b:
                record["identical"].append(name)
            else:
                try:
                    record["differing"][name] = leaves(json.loads(a), json.loads(b))[:40]
                except ValueError:
                    record["differing"][name] = ["(not JSON)"]
        document["runs"][run.name] = record
    out.write_text(json.dumps(document, indent=2) + "\n")
    print(json.dumps(document, indent=1)[:6000])
    return 0


if __name__ == "__main__":
    sys.exit(main())
