#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card R131-INSTANCE-CONSTRUCTORS: unified diff of a function's body between
a reference source root and each other root given (brace-matched from the
definition line). Usage: bodies.py FILE FUNCTION REFERENCE ROOT..."""
import difflib
import pathlib
import re
import sys


def body(root, name, function):
    lines = (pathlib.Path(root) / name).read_text(errors="replace").splitlines()
    start = next(i for i, line in enumerate(lines)
                 if re.match(r"^\S.*\b" + function + r"\(", line) and not line.rstrip().endswith(";"))
    depth, seen = 0, False
    for end in range(start, len(lines)):
        depth += lines[end].count("{") - lines[end].count("}")
        seen = seen or "{" in lines[end]
        if seen and depth == 0:
            return start + 1, lines[start:end + 1]
    raise SystemExit(f"{root}: unterminated {function}")


name, function, reference = sys.argv[1:4]
ref_start, ref = body(reference, name, function)
for root in sys.argv[4:]:
    start, other = body(root, name, function)
    print(f"== {function} {name}: {reference}:{ref_start} vs {root}:{start}")
    diff = list(difflib.unified_diff(ref, other, "reference", "other", n=0, lineterm=""))
    print("\n".join(diff) if diff else "(identical)")
