#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""MEMORY-MODEL-COMPAT-LAYER: the pinned fixtures' recorded target is the
target the pinned production build preprocessed them for.

For each translation unit a ``tests/fixtures/fb_046accf6/`` fixture was cut
from (``src/flb_input_chunk.c``, ``plugins/in_storage_backlog/sb.c``), asks
the compile command's own compiler, with the command's own target selections
(``--target``/``-target``/``-m32``/``-m64``/``-mabi``), for its effective
triple (``-print-target-triple``) and compares it with the record
``crates/qcore-c-gateway/tests/fixtures/fb_046accf6/TARGET``.

Usage: ``target_record.py <prepared fb-046accf6 directory> <repository root>``.
Exit 0 means every unit's triple equals the record; the result is JSON.
"""

from __future__ import annotations

import json
import shlex
import subprocess
import sys
from pathlib import Path

UNITS = ["src/flb_input_chunk.c", "plugins/in_storage_backlog/sb.c"]
RECORD = "crates/qcore-c-gateway/tests/fixtures/fb_046accf6/TARGET"


def selections(args: list[str]) -> list[str]:
    out: list[str] = []
    for index, arg in enumerate(args):
        if arg.startswith(("--target=", "-mabi=")) or arg in ("-m32", "-m64"):
            out.append(arg)
        elif arg in ("-target", "--target") and index + 1 < len(args):
            out += [arg, args[index + 1]]
    return out


def main() -> int:
    prepared, root = Path(sys.argv[1]), Path(sys.argv[2])
    record = (root / RECORD).read_text().rstrip("\n")
    source_root = prepared / "fluent-bit-clang-source"
    database = json.loads((prepared / "fluent-bit-clang-production/compile_commands.json").read_text())
    rows = []
    for unit in UNITS:
        source = str(source_root / unit)
        entry = next(
            e for e in database
            if e["file"] == source and "fluent_bit_shared_EXPORTS" not in e["command"]
        )
        args = shlex.split(entry["command"])
        chosen = selections(args)
        triple = subprocess.run(
            [args[0], *chosen, "-print-target-triple"],
            cwd=entry["directory"], capture_output=True, text=True, check=True,
        ).stdout.strip()
        rows.append({"unit": unit, "compiler": args[0], "selections": chosen,
                     "triple": triple, "matches": triple == record})
    print(json.dumps({"record": record, "units": rows}, indent=1))
    return 0 if all(row["matches"] for row in rows) else 1


if __name__ == "__main__":
    sys.exit(main())
