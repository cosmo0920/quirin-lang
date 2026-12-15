#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

"""Card LOOP-NULL-STORE-AFTER-RELEASE census: release-then-null-store loops.

Scans the C sources of every unit of a compile database (source text, not
preprocessed text) for a loop body (`for`, `while`, `do`, or a macro loop whose
name ends in `foreach`/`foreach_safe`) that calls a declared release
`R(NAME)` with one plain-name argument and, later in the same body, stores
null into the same name (`NAME = NULL;`, `NAME = 0;`, `NAME = (void *) 0;`).
A release is any `extern fn` of the given contract roots whose first
parameter carries `resource_released(<param>, nullable|nonnull)`.

Comments and string literals are blanked before the scan. Macro-expanded
releases and loops are not seen: this is a source-text census, an under-count
of the preprocessed units. Read-only; writes one JSON file. Usage:

    python3 -I census.py --compile-db <compile_commands.json> \
        --contracts <dir> [--contracts <dir> ...] [--root <source root>] \
        --out census.json
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from collections import Counter

HEAD = re.compile(r"(\w+)\s*\(([^)]*)\)")
INHERIT = re.compile(r"[^{;]*?contract\s+inherit\s+(?:\w+::)*(\w+)\s*;")
RELEASED = re.compile(r"resource_released\(\s*(\w+)\s*,\s*(nullable|nonnull)\s*\)")
LOOP = re.compile(r"\b(for|while|do|\w*foreach(?:_safe)?)\b")
CALL = re.compile(r"\b(\w+)\s*\(\s*(\w+)\s*\)\s*;")


def releases(roots: list[str]) -> dict[str, str]:
    """`name -> nullability` of every declared single-object release, through
    `contract inherit <module>::<name>;` as well."""
    own: dict[str, str] = {}
    inherits: dict[str, str] = {}
    for root in roots:
        for directory, _, files in os.walk(root):
            for name in sorted(files):
                if not name.endswith((".qv", ".qcore")):
                    continue
                with open(os.path.join(directory, name), encoding="utf-8") as handle:
                    text = handle.read()
                for chunk in text.split("extern fn ")[1:]:
                    head = HEAD.match(chunk)
                    if not head:
                        continue
                    fn, params = head.group(1), head.group(2)
                    rest = chunk[head.end():]
                    inherit = INHERIT.match(rest)
                    if inherit:
                        inherits.setdefault(fn, inherit.group(1))
                        continue
                    first = [p.split(":")[0].strip() for p in params.split(",") if p.strip()]
                    for released in RELEASED.finditer(rest):
                        if first and released.group(1) == first[0]:
                            previous = own.get(fn)
                            mode = released.group(2)
                            own[fn] = mode if previous in (None, mode) else "mixed"
    found = dict(own)
    for fn, base in inherits.items():
        if fn not in found and base in own:
            found[fn] = own[base]
    return found


def blank(text: str) -> str:
    """Blank comments and string/char literals, keeping newlines and offsets."""
    out = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if text.startswith("/*", i):
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append(re.sub(r"[^\n]", " ", text[i:j]))
            i = j
        elif text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif c in "\"'":
            j = i + 1
            while j < n and text[j] != c:
                j += 2 if text[j] == "\\" else 1
            j = min(j + 1, n)
            out.append(c + re.sub(r"[^\n]", " ", text[i + 1 : j - 1]) + (c if j - 1 > i else ""))
            i = j
        else:
            out.append(c)
            i += 1
    return "".join(out)


def match_close(text: str, start: int, open_c: str, close_c: str) -> int:
    depth = 0
    for k in range(start, len(text)):
        if text[k] == open_c:
            depth += 1
        elif text[k] == close_c:
            depth -= 1
            if depth == 0:
                return k
    return -1


def loop_bodies(text: str):
    """Yield `(kind, body_start, body_end)` for every braced loop body."""
    for match in LOOP.finditer(text):
        kind = match.group(1)
        k = match.end()
        if kind != "do":
            while k < len(text) and text[k].isspace():
                k += 1
            if k >= len(text) or text[k] != "(":
                continue
            k = match_close(text, k, "(", ")")
            if k < 0:
                continue
            k += 1
        while k < len(text) and text[k].isspace():
            k += 1
        if k < len(text) and text[k] == "{":
            end = match_close(text, k, "{", "}")
            if end > 0:
                yield ("macro" if kind not in ("for", "while", "do") else kind, k, end)


def scan(path: str, released: dict[str, str]) -> list[dict]:
    with open(path, encoding="utf-8", errors="replace") as handle:
        text = blank(handle.read())
    rows = {}
    for kind, start, end in loop_bodies(text):
        body = text[start:end]
        for call in CALL.finditer(body):
            callee, name = call.group(1), call.group(2)
            if callee not in released:
                continue
            store = re.compile(
                rf"(?<![\w.>]){re.escape(name)}\s*=\s*(NULL|0|\(\s*void\s*\*\s*\)\s*0)\s*;"
            ).search(body, call.end())
            if not store:
                continue
            line = text.count("\n", 0, start + call.start()) + 1
            store_line = text.count("\n", 0, start + store.start()) + 1
            key = (line, callee, name)
            # The innermost loop is the last one yielded that contains the call.
            rows[key] = {
                "file": path,
                "line": line,
                "store_line": store_line,
                "callee": callee,
                "nullability": released[callee],
                "name": name,
                "loop": kind,
            }
    return sorted(rows.values(), key=lambda row: row["line"])


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--compile-db", required=True)
    parser.add_argument("--contracts", action="append", required=True)
    parser.add_argument("--root", help="record file paths relative to this source root")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    released = releases(args.contracts)
    with open(args.compile_db, encoding="utf-8") as handle:
        entries = json.load(handle)
    files = sorted(
        {
            os.path.normpath(os.path.join(entry["directory"], entry["file"]))
            for entry in entries
            if entry["file"].endswith(".c")
        }
    )
    rows = []
    for path in files:
        if os.path.exists(path):
            rows.extend(scan(path, released))
    if args.root:
        for row in rows:
            row["file"] = os.path.relpath(row["file"], args.root)
    summary = {
        "units": len(files),
        "declared_releases": len(released),
        "sites": len(rows),
        "units_with_a_site": len({row["file"] for row in rows}),
        "by_nullability": dict(Counter(row["nullability"] for row in rows)),
        "by_loop": dict(Counter(row["loop"] for row in rows)),
    }
    with open(args.out, "w", encoding="utf-8") as handle:
        json.dump({"schema": "quirin-loop-null-store-census/1", "summary": summary, "rows": rows}, handle, indent=1, sort_keys=True)
        handle.write("\n")
    json.dump(summary, sys.stdout, indent=1, sort_keys=True)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
