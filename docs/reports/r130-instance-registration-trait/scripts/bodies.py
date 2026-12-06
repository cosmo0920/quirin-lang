#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card R130-INSTANCE-TRAIT: print the unified diff of `flb_output_new`'s
body (src/flb_output.c) and of `flb_processor_create`
(src/flb_processor.c) between the reviewed tree and each live tree, so the
custody-relevant lines can be read. Usage: bodies.py REVIEWED LIVE..."""
import difflib
import pathlib
import sys

FUNCTIONS = [
    ("src/flb_output.c", "struct flb_output_instance *flb_output_new("),
    ("src/flb_processor.c", "struct flb_processor *flb_processor_create("),
]


def body(tree, path, head):
    lines = (pathlib.Path(tree) / path).read_text(errors="replace").splitlines()
    start = next(i for i, line in enumerate(lines) if line.startswith(head))
    end = next(i for i in range(start, len(lines)) if lines[i] == "}")
    return lines[start : end + 1]


reviewed = sys.argv[1]
for live in sys.argv[2:]:
    for path, head in FUNCTIONS:
        print(f"=== {path} {head} : {reviewed} -> {live}")
        diff = difflib.unified_diff(
            body(reviewed, path, head), body(live, path, head), lineterm="", n=0
        )
        for line in diff:
            print(line)
