#!/usr/bin/env python3
"""cli_run.py BINARY ROOT LIST OUT -- run `quirin check` and `quirin emit -o`
on every listed file (relative to ROOT), each alone, and write OUT/cli.jsonl
(exit, stdout, stderr per command) plus OUT/emit/<path>.c."""
import json
import pathlib
import subprocess
import sys


def main() -> int:
    binary, root, listing, out = sys.argv[1:5]
    root = pathlib.Path(root)
    out = pathlib.Path(out)
    (out / "emit").mkdir(parents=True, exist_ok=True)
    rows = []
    for rel in pathlib.Path(listing).read_text().split():
        check = subprocess.run([binary, "check", rel], cwd=root, capture_output=True)
        target = out / "emit" / f"{rel}.c"
        target.parent.mkdir(parents=True, exist_ok=True)
        emit = subprocess.run([binary, "emit", rel, "-o", str(target)], cwd=root, capture_output=True)
        rows.append({
            "path": rel,
            "check": [check.returncode, check.stdout.decode("utf-8", "replace"), check.stderr.decode("utf-8", "replace")],
            "emit": [emit.returncode, emit.stdout.decode("utf-8", "replace"), emit.stderr.decode("utf-8", "replace")],
        })
    (out / "cli.jsonl").write_text("".join(json.dumps(row, sort_keys=True) + "\n" for row in rows))
    print(len(rows), "files")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
