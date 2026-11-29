#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FB-LEDGER-LOOP-SITES: the probe fixture is the pinned text, byte for byte.

Adapted from FB-MBL-PINNED-BODIES' ``pinned_text.py`` (commit ``b01503159``).
Preprocesses Fluent Bit 046accf6's ``plugins/in_storage_backlog/sb.c`` with the
pinned production build's own compile command, extracts the *definition* of
``sb_remove_chunk_from_segregated_backlog`` (the unit also carries its forward
declaration), drops blank lines and line markers, and compares the result with
``crates/qcore-c-gateway/tests/fixtures/fb_046accf6/sb_remove_chunk.c``.

Usage: ``pinned_text.py <prepared fb-046accf6 directory> <repository root>
[--write]``. ``--write`` writes the extracted text to the fixture first (used
once to create it). Exit 0 means identical; the SHA-256 of the source, the
preprocessed unit and the fixture are printed as JSON.
"""

from __future__ import annotations

import hashlib
import json
import re
import shlex
import subprocess
import sys
from pathlib import Path

HEADER = "static void sb_remove_chunk_from_segregated_backlog(struct cio_chunk *target_chunk,"
FIXTURE = "crates/qcore-c-gateway/tests/fixtures/fb_046accf6/sb_remove_chunk.c"


def extract(lines: list[str]) -> tuple[int, str]:
    out: list[str] = []
    definitions = 0
    for start in (i for i, line in enumerate(lines) if line == HEADER):
        # A declaration ends with `;` before any `{`; the definition opens a body.
        opening = ""
        for line in lines[start:]:
            if "{" in line or ";" in line:
                opening = line
                break
        if "{" not in opening:
            continue
        definitions += 1
        depth, seen = 0, False
        for line in lines[start:]:
            depth += line.count("{") - line.count("}")
            seen = seen or "{" in line
            if line.strip() and not re.match(r'^# \d+ "', line):
                out.append(line)
            if seen and depth == 0:
                break
        out.append("")
    return definitions, "\n".join(out)


def main() -> int:
    prepared, root = Path(sys.argv[1]), Path(sys.argv[2])
    source_root = prepared / "fluent-bit-clang-source"
    source = source_root / "plugins/in_storage_backlog/sb.c"
    database = prepared / "fluent-bit-clang-production/compile_commands.json"
    entry = next(e for e in json.loads(database.read_text()) if e["file"] == str(source))
    args = shlex.split(entry["command"])
    cut = args.index("-o")
    del args[cut : cut + 2]
    if "-c" in args:
        args.remove("-c")
    unit = subprocess.run(
        args + ["-E", "-o", "-"], cwd=entry["directory"], capture_output=True, text=True, check=True
    ).stdout
    definitions, extracted = extract(unit.split("\n"))
    if definitions != 1:
        print(f"expected one definition, found {definitions}", file=sys.stderr)
        return 1
    if "--write" in sys.argv[3:]:
        (root / FIXTURE).write_text(extracted)
    fixture = (root / FIXTURE).read_text()
    digest = lambda data: hashlib.sha256(data.encode() if isinstance(data, str) else data).hexdigest()
    print(
        json.dumps(
            {
                "source_sha256": digest(source.read_bytes()),
                "preprocessed_sha256": digest(unit),
                "extracted_sha256": digest(extracted),
                "fixture_sha256": digest(fixture),
                "identical": extracted == fixture,
            },
            indent=1,
        )
    )
    return 0 if extracted == fixture else 1


if __name__ == "__main__":
    sys.exit(main())
