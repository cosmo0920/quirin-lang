#!/usr/bin/env python3
"""Card AUDIT-WALL-TIME-MEASURE: how the 10p/10q sync pre-pass scales.

    sync_scale.py SIDE_TREE PREPARED OUT N...

For each N: a copy of the prepared compile database holding its first N
entries (in database order) plus lib/librdkafka-2.15.0/src/cJSON.c's, a
one-unit selection of that file, and one timed `quirin-audit current` run
(the side tree's opt-in provider selection, QCORE_AUDIT_PROGRESS=1, 16 jobs).
The sync pre-pass runs over every database entry between the member-facts
pre-pass's end and the unit phase's begin, so its wall time is that gap.
Measurement only: a truncated database is a different program, so no verdict
of these runs means anything; only the gap is read.
"""

import json
import re
import subprocess
import sys
import time
from pathlib import Path

SELECTED = "lib/librdkafka-2.15.0/src/cJSON.c"
ENV = "/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh"
HERE = Path(__file__).resolve().parent


def main() -> int:
    tree, prepared, out = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
    sizes = [int(n) for n in sys.argv[4:]]
    out.mkdir(parents=True, exist_ok=True)
    source = prepared / "fluent-bit-clang-source"
    database = json.loads((prepared / "fluent-bit-clang-production/compile_commands.json").read_text())
    selected = [e for e in database if e["file"].endswith("/" + SELECTED)]
    providers = subprocess.run(
        ["python3", str(tree / "docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py"), str(tree)],
        check=True, capture_output=True, text=True).stdout.split("\n")
    providers = [p for p in providers if p]
    selection = out / "selection.json"
    selection.write_text(json.dumps({"schema_version": 1, "name": "sync-scale", "description": "measurement only",
                                     "groups": [{"library": "librdkafka", "label": "sync-scale", "files": [SELECTED]}]}, indent=2))
    rows = []
    for n in sizes:
        run = out / f"n{n}"
        run.mkdir()
        entries = database[:n] + [e for e in selected if e not in database[:n]]
        db = run / "compile_commands.json"
        db.write_text(json.dumps(entries, indent=2))
        argv = ["sh", ENV, str(tree / "target/release/quirin-audit"), "current",
                "--checkout", str(source), "--profile-directory", str(tree / "contract/profiles/fluent-bit"),
                "--compile-database", str(db), "--selection", str(selection),
                "--load-path", str(tree / "providers/user-crates-load-path.json"), *providers,
                "--report", str(run / "resource-diagnostics.json"), "--jobs", "16"]
        env = {"QCORE_AUDIT_PROGRESS": "1", "SOURCE_DATE_EPOCH": "1767225600",
               "QCORE_LIBRARY_VERSION_COMPILE_DATABASE": str(db)}
        code = subprocess.run([sys.executable, str(HERE / "timed.py"), str(run / "run"), "--", *argv],
                              env={**__import__("os").environ, **env}).returncode
        text = (run / "run.stderr").read_text(errors="replace")
        end = re.search(r"\[\s*([0-9.]+)\] progress: \[\d+s\] member facts pre-pass: end", text)
        begin = re.search(r"\[\s*([0-9.]+)\] progress: \[\d+s\] units under the loaded contracts: begin", text)
        record = json.loads((run / "run.json").read_text())
        files = len({e["file"] for e in entries})
        row = {"entries": len(entries), "files": files, "exit": code, "wall": record["wall_seconds"],
               "max_rss_kib": record["max_rss_kib"],
               "sync_prepass_seconds": (float(begin.group(1)) - float(end.group(1))) if begin and end else None,
               "source_bytes": sum((Path(e["directory"]) / e["file"]).stat().st_size if not Path(e["file"]).is_absolute()
                                   else Path(e["file"]).stat().st_size for e in entries)}
        rows.append(row)
        print(json.dumps(row), flush=True)
        (out / "scale.json").write_text(json.dumps(rows, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
