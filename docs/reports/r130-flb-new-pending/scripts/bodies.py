#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Extract flb_output_new / flb_filter_new bodies at each revision and diff
them against 1a9b0d532 (card R130-FLB-NEW-PENDING)."""
import difflib
import re
import sys

P = "/home/cosmo/Documents/GitHub/quirin-lang/private/"
TREES = {
    "1a9b0d532": P + "fb-1a9b0d532/fluent-bit-clang-source",
    "66910c10": P + "live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source",
    "046accf6": P + "live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source",
    "6d12f29c": P + "live-inputs/private/w47-tail/attempt-1/prep/fluent-bit-clang-source",
}
FUNCS = {"flb_output_new": "src/flb_output.c", "flb_filter_new": "src/flb_filter.c"}


def body(tree, name, path):
    lines = open(f"{tree}/{path}", encoding="utf-8", errors="replace").read().split("\n")
    for i, line in enumerate(lines):
        if re.match(rf"^struct \w+ \*{name}\(", line):
            for j in range(i, len(lines)):
                if lines[j] == "}":
                    return i + 1, lines[i:j + 1]
    return None, []


for name, path in FUNCS.items():
    ref_line, ref = body(TREES["1a9b0d532"], name, path)
    for rev, tree in TREES.items():
        if rev == "1a9b0d532":
            continue
        line, other = body(tree, name, path)
        diff = list(difflib.unified_diff(other, ref, f"{rev}:{path}:{line}",
                                         f"1a9b0d532:{path}:{ref_line}", lineterm="", n=1))
        print(f"== {name} {rev} (line {line}, {len(other)} lines) vs 1a9b0d532 (line {ref_line}, {len(ref)} lines): "
              f"{'identical' if not diff else 'differs'}")
        if diff and (len(sys.argv) < 2 or sys.argv[1] == rev):
            print("\n".join(diff))
