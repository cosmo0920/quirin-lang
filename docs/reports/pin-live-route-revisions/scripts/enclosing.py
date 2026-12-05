#!/usr/bin/env python3
"""enclosing.py file:line...: name the top-level function enclosing each line (system tree)."""
import re, sys

S = "/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source"
for arg in sys.argv[1:]:
    f, n = arg.rsplit(":", 1)
    lines = open(f"{S}/{f}", encoding="utf-8", errors="replace").read().split("\n")
    n = int(n)
    name = "?"
    for i in range(n - 1, -1, -1):
        m = re.match(r"^[A-Za-z_][\w \*]*?\b(\w+)\s*\(", lines[i])
        if m and not lines[i].rstrip().endswith(";"):
            name = f"{m.group(1)}@{i + 1}"
            break
    print(f"{arg}\t{name}\t{lines[n - 1].strip()[:90]}")
