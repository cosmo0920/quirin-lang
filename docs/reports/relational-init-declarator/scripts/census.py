#!/usr/bin/env python3
"""census.py TREE DECLARED -- RELATIONAL-INIT-DECLARATOR: a lexical census
of initialized declarations `SPECIFIERS NAME = CALLEE(...);` whose next
statement is an `if` mentioning NAME, in TREE's .c files (comments and string
literals blanked). DECLARED lists the callees with a declared return-code
disposition, one per line. Prints, as JSON, the counts by specifier spelling
(all callees, and declared callees only) and every declared-callee site."""
import collections
import json
import pathlib
import re
import sys

COMMENT = re.compile(r"/\*.*?\*/|//[^\n]*|\"(?:\\.|[^\"\\\n])*\"|'(?:\\.|[^'\\\n])*'", re.S)
SITE = re.compile(
    r"(?:^|[;{}])\s*((?:[A-Za-z_]\w*\s+)+)([A-Za-z_]\w*)\s*=\s*([A-Za-z_]\w*)\s*\(", re.M)
ADMITTED = {"const", "int", "long", "signed"}
KEYWORDS = {"return", "else", "do", "goto", "case", "default", "sizeof", "typedef", "struct",
            "union", "enum"}


def blank(match):
    return re.sub(r"[^\n]", " ", match.group(0))


def close_of(text, at):
    depth = 0
    for index in range(at, len(text)):
        if text[index] == "(":
            depth += 1
        elif text[index] == ")":
            depth -= 1
            if depth == 0:
                return index
    return None


def main() -> int:
    tree = pathlib.Path(sys.argv[1])
    declared = set(pathlib.Path(sys.argv[2]).read_text().split())
    every, declared_counts, sites = collections.Counter(), collections.Counter(), []
    for path in sorted(tree.rglob("*.c")):
        if not path.is_file():
            continue
        text = COMMENT.sub(blank, path.read_text(errors="replace"))
        for match in SITE.finditer(text):
            specifiers = match.group(1).split()
            if KEYWORDS & set(specifiers):
                continue
            name, callee = match.group(2), match.group(3)
            close = close_of(text, match.end() - 1)
            if close is None:
                continue
            rest = text[close + 1:]
            tested = re.match(r"\s*;\s*if\s*\(", rest)
            if not tested:
                continue
            if_close = close_of(rest, tested.end() - 1)
            if if_close is None or not re.search(rf"\b{name}\b", rest[tested.end():if_close]):
                continue
            spelling = " ".join(specifiers)
            every[spelling] += 1
            if callee in declared:
                declared_counts[spelling] += 1
                sites.append({
                    "file": str(path.relative_to(tree)),
                    "line": text.count("\n", 0, match.start(2)) + 1,
                    "type": spelling, "callee": callee,
                    "admitted_type": set(specifiers) <= ADMITTED and specifiers != ["const"],
                })
    print(json.dumps({
        "every_callee_by_type": dict(every.most_common()),
        "declared_callee_by_type": dict(declared_counts.most_common()),
        "declared_sites": sites,
    }, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
