#!/usr/bin/env python3
"""Card FQ-07, measurement only: compare every report artifact
(`resource-diagnostics*.json`, `monkey-source.json`) and the console
(`run.stdout`) of timing-device runs against the first run given.

    compare.py OUT.json RUN_DIR...

Each run's own directory and its side tree (the release binary's tree, from
run.json's argv[0]) are the only bytes that legitimately differ between runs,
so both are replaced by RUN and SIDE before comparing; `raw_identical` says
whether the unreplaced bytes also match. A differing JSON file lists its
differing JSON paths (at most 40).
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
    files = {p.name: p for p in sorted(run.glob("*.json"))
             if p.name.startswith(("resource-diagnostics", "monkey-source"))}
    files["run.stdout"] = run / "run.stdout"
    return files


def side(run: Path) -> str:
    binary = Path(json.loads((run / "run.json").read_text())["argv"][0])
    return str(binary.parents[2])  # SIDE/target/release/quirin-audit


def normal(path: Path, run: Path) -> bytes:
    return (path.read_bytes().replace(str(run).encode(), b"RUN")
            .replace(side(run).encode(), b"SIDE"))


def main() -> int:
    out, runs = Path(sys.argv[1]), [Path(p).resolve() for p in sys.argv[2:]]
    base = runs[0]
    base_files = artifacts(base)
    document = {"base": base.name, "runs": {}}
    for run in runs[1:]:
        files = artifacts(run)
        record = {"identical": [], "raw_identical": [], "differing": {},
                  "missing": sorted(set(base_files) - set(files)),
                  "extra": sorted(set(files) - set(base_files))}
        for name in sorted(set(base_files) & set(files)):
            if base_files[name].read_bytes() == files[name].read_bytes():
                record["raw_identical"].append(name)
            a, b = normal(base_files[name], base), normal(files[name], run)
            if a == b:
                record["identical"].append(name)
                continue
            try:
                record["differing"][name] = leaves(json.loads(a), json.loads(b))[:40]
            except ValueError:
                lines_a, lines_b = a.splitlines(), b.splitlines()
                record["differing"][name] = [
                    f"line {i + 1}" for i, (x, y) in enumerate(zip(lines_a, lines_b)) if x != y
                ][:40] + ([f"line count {len(lines_a)} vs {len(lines_b)}"]
                          if len(lines_a) != len(lines_b) else [])
        document["runs"][run.name] = record
    out.write_text(json.dumps(document, indent=1) + "\n")
    print(json.dumps(document, indent=1)[:6000])
    return 0


if __name__ == "__main__":
    sys.exit(main())
