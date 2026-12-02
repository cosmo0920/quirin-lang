#!/usr/bin/env python3
"""census.py TREE DECLARED -- RELATIONAL-INIT-DECLARATOR: a lexical census
of initialized declarations `SPECIFIERS NAME = CALLEE(...);` whose next
statement is an `if` mentioning NAME, in TREE's .c files (comments and string
literals blanked). DECLARED lists the callees with a declared return-code
disposition, one per line. A callee is a candidate for a body-derived
disposition (rule 11r(4)) when the tree defines it as an `int` function whose
every `return` is a plain integer literal, two values at least. Prints, as
JSON, the counts by specifier spelling (all callees, and declared or
candidate callees) and every declared or candidate site."""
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


DEFINITION = re.compile(
    r"^(?:static\s+)?(?:inline\s+)?int\s+([A-Za-z_]\w*)\s*\([^;{)]*\)\s*\{", re.M)
RETURN = re.compile(r"\breturn\b([^;]*);")
LITERAL = re.compile(r"\s*\(?\s*-?\s*\d+\s*\)?\s*")


def literal_helpers(texts):
    """The `int` functions whose every return is an integer literal, two
    distinct values at least."""
    helpers = set()
    for text in texts:
        for match in DEFINITION.finditer(text):
            start = match.end() - 1
            depth, at = 0, start
            while at < len(text):
                depth += {"{": 1, "}": -1}.get(text[at], 0)
                if depth == 0:
                    break
                at += 1
            values = [r.group(1) for r in RETURN.finditer(text[start:at + 1])]
            if values and all(LITERAL.fullmatch(v) for v in values) \
                    and len({re.sub(r"[\s()]", "", v) for v in values}) >= 2:
                helpers.add(match.group(1))
    return helpers


def main() -> int:
    tree = pathlib.Path(sys.argv[1])
    declared = set(pathlib.Path(sys.argv[2]).read_text().split())
    every, declared_counts, sites = collections.Counter(), collections.Counter(), []
    texts = {}
    for path in sorted(tree.rglob("*.c")):
        if path.is_file():
            texts[path] = COMMENT.sub(blank, path.read_text(errors="replace"))
    helpers = literal_helpers(texts.values())
    for path, text in texts.items():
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
            if callee in declared or callee in helpers:
                declared_counts[spelling] += 1
                sites.append({
                    "source": "declared" if callee in declared else "literal-helper",
                    "file": str(path.relative_to(tree)),
                    "line": text.count("\n", 0, match.start(2)) + 1,
                    "type": spelling, "callee": callee,
                    "admitted_type": set(specifiers) <= ADMITTED and specifiers != ["const"],
                })
    print(json.dumps({
        "every_callee_by_type": dict(every.most_common()),
        "declared_or_helper_callee_by_type": dict(declared_counts.most_common()),
        "declared_or_helper_sites": sites,
    }, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
