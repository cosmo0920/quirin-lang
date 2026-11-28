#!/usr/bin/env python3
"""call_shapes.py TREE -- FLB-SDS-REALLOC-CONTRACTS: a lexical census of the
calls to the flb_sds functions this card reads, in TREE's src/, plugins/ and
lib/ C files (src/flb_sds.c itself excluded). For each call it records the
actual count and whether the result is used (the call is not a bare
expression statement). A lexical reading, not the gateway's: it is the size of
the call shapes a declaration covers, never a verdict."""
import collections
import json
import pathlib
import re
import sys

NAMES = [
    "flb_sds_create", "flb_sds_create_size", "flb_sds_increase", "flb_sds_cat",
    "flb_sds_cat_esc", "flb_sds_copy", "flb_sds_cat_safe", "flb_sds_cat_utf8",
    "flb_sds_printf", "flb_sds_snprintf", "flb_sds_trim",
]
CALL = re.compile(r"\b(" + "|".join(NAMES) + r")\s*\(")


def actuals(text, open_at):
    depth, count, at, in_str = 0, 1, open_at, None
    empty = True
    while at < len(text):
        ch = text[at]
        if in_str:
            if ch == "\\":
                at += 2
                continue
            if ch == in_str:
                in_str = None
        elif ch in "\"'":
            in_str = ch
            empty = False
        elif ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
            if depth == 0:
                return (0 if empty else count), at
        elif ch == "," and depth == 1:
            count += 1
        elif not ch.isspace() and depth >= 1:
            empty = False
        at += 1
    return count, at


def main() -> int:
    tree = pathlib.Path(sys.argv[1])
    rows = collections.defaultdict(collections.Counter)
    for path in sorted(tree.glob("src/**/*.c")) + sorted(tree.glob("plugins/**/*.c")) + sorted(tree.glob("lib/**/*.c")):
        rel = str(path.relative_to(tree))
        if rel == "src/flb_sds.c":
            continue
        text = path.read_text(errors="replace")
        for match in CALL.finditer(text):
            line_start = text.rfind("\n", 0, match.start()) + 1
            prefix = text[line_start:match.start()].strip()
            if prefix.startswith(("#", "*", "//", "/*")):
                continue
            # a declaration or definition, not a call
            if re.search(r"(flb_sds_t|int|char)\s*\*?\s*$", prefix):
                continue
            count, close = actuals(text, match.end() - 1)
            tail = text[close + 1:close + 3].lstrip()
            bare = (prefix == "" or prefix.endswith(("{", "}", ";", ")"))) and tail.startswith(";")
            rows[match.group(1)][f"actuals={count} {'discarded' if bare else 'used'}"] += 1
    json.dump({k: dict(sorted(v.items())) for k, v in sorted(rows.items())}, sys.stdout, indent=1)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
