#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FQ-75 static census: function-like macros whose body writes a parameter
through a parenthesised spelling (`( p ) = …`, `( p ) op= …`, `( p ) ++`,
`++ ( p )`, `& ( p )`), and direct parenthesised writes in `.c` files.

Usage: macro_census.py ROOT [ROOT...]   (an extracted source tree, e.g.
`git archive da48bebb plugins src include lib | tar -x`). Read-only; prints
JSON. A static over-approximation of where the token readers can meet a
parenthesised write after preprocessing; not an audit measurement.
"""
import json
import os
import re
import sys

WRITE = re.compile(
    r"(?<![\w)\]])\(\s*([A-Za-z_]\w*)\s*\)\s*(?:=(?!=)|\+\+|--|[-+*/%&|^]=|<<=|>>=)"
    r"|(?:\+\+|--)\s*\(\s*([A-Za-z_]\w*)\s*\)"
    r"|(?<![&\w)])&\s*\(\s*([A-Za-z_]\w*)\s*\)"
)
DEFINE = re.compile(r"\s*#\s*define\s+(\w+)\(([^)]*)\)(.*)")


def scan(root):
    macros, direct = [], []
    for directory, _, files in sorted(os.walk(root)):
        for name in sorted(files):
            if not name.endswith((".h", ".c")):
                continue
            path = os.path.join(directory, name)
            with open(path, errors="ignore") as handle:
                text = handle.read().replace("\\\n", " ")
            for number, line in enumerate(text.split("\n"), 1):
                found = DEFINE.match(line)
                if found:
                    params = {p.strip() for p in found.group(2).split(",")}
                    names = sorted({
                        next(g for g in hit.groups() if g)
                        for hit in WRITE.finditer(found.group(3))
                    } & params)
                    if names:
                        macros.append({"file": path, "macro": found.group(1), "params": names})
                elif name.endswith(".c") and not line.lstrip().startswith("#"):
                    names = sorted({next(g for g in hit.groups() if g) for hit in WRITE.finditer(line)})
                    if names:
                        direct.append({"file": path, "line": number, "names": names})
    return macros, direct


def main():
    out = {}
    for root in sys.argv[1:]:
        macros, direct = scan(root)
        out[root] = {"macros": macros, "direct": direct}
    json.dump(out, sys.stdout, indent=1, sort_keys=True)
    print()


if __name__ == "__main__":
    main()
