#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FB-MBL-PINNED-BODIES: the probe fixture is the pinned text, byte for byte.

Preprocesses Fluent Bit 046accf6's ``src/flb_input_chunk.c`` with the pinned
production build's own compile command, extracts ``flb_input_chunk_set_limits``,
``flb_input_chunk_protect`` and ``input_chunk_append_raw``, drops blank lines
and line markers, spells ``__FILE__`` relative to the checkout, and compares
the result with
``crates/qcore-c-gateway/tests/fixtures/fb_046accf6/mem_buf_limit_bodies.c``.

Usage: ``pinned_text.py <prepared fb-046accf6 directory> <repository root>``.
Exit 0 means identical; the SHA-256 of the source, the preprocessed unit and
the fixture are printed as JSON.
"""

from __future__ import annotations

import hashlib
import json
import re
import shlex
import subprocess
import sys
from pathlib import Path

FUNCTIONS = [
    "size_t flb_input_chunk_set_limits(struct flb_input_instance *in)",
    "static inline int flb_input_chunk_protect(struct flb_input_instance *i, size_t just_written_size)",
    "static int input_chunk_append_raw(struct flb_input_instance *in,",
]
FIXTURE = "crates/qcore-c-gateway/tests/fixtures/fb_046accf6/mem_buf_limit_bodies.c"


def main() -> int:
    prepared, root = Path(sys.argv[1]), Path(sys.argv[2])
    source_root = prepared / "fluent-bit-clang-source"
    source = source_root / "src/flb_input_chunk.c"
    database = prepared / "fluent-bit-clang-production/compile_commands.json"
    entry = next(
        e
        for e in json.loads(database.read_text())
        if e["file"] == str(source) and "fluent_bit_shared_EXPORTS" not in e["command"]
    )
    args = shlex.split(entry["command"])
    cut = args.index("-o")
    del args[cut : cut + 2]
    if "-c" in args:
        args.remove("-c")
    unit = subprocess.run(
        args + ["-E", "-o", "-"], cwd=entry["directory"], capture_output=True, text=True, check=True
    ).stdout
    lines = unit.split("\n")
    out: list[str] = []
    for header in FUNCTIONS:
        start = next(i for i, line in enumerate(lines) if line == header)
        depth, seen = 0, False
        for line in lines[start:]:
            depth += line.count("{") - line.count("}")
            seen = seen or "{" in line
            if line.strip() and not re.match(r'^# \d+ "', line):
                out.append(line.replace(f'"{source}"', '"src/flb_input_chunk.c"'))
            if seen and depth == 0:
                break
        out.append("")
    extracted = "\n".join(out)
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
