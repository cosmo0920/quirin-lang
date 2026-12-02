#!/usr/bin/env python3
"""census.py TREE DECLARED -- RELATIONAL-STORED-RETURN-OBJECT-TYPE: a lexical
census of rule 11r(2)'s two assignment spellings in TREE's .c files (comments
and string literals blanked):

* stored: `NAME = CALLEE(...);` at a statement boundary, the next statement an
  `if` whose condition mentions NAME;
* written: `if ((NAME = CALLEE(...)) ...` (any parenthesization of the
  assignment inside an `if` condition).

DECLARED lists the callees with a declared return-code disposition, one per
line. A callee is a candidate for a body-derived disposition (rule 11r(4))
when the tree defines it as an `int` function whose every `return` is a plain
integer literal, two values at least (RELATIONAL-INIT-DECLARATOR's
census.py, reused). For each site of such a callee the declared type of NAME
is the specifier text of the nearest preceding declaration `TYPE NAME;` /
`TYPE NAME =` / `TYPE NAME,` in the same file, read lexically (a typedef is
reported by name; Clang's resolution is the tip's own, measured separately).
Prints JSON: counts by form and type, and every site."""
import collections
import json
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[2]
                       / "relational-init-declarator" / "scripts"))
from census import COMMENT, blank, close_of, literal_helpers  # noqa: E402

STORED = re.compile(r"(?:^|[;{}])\s*([A-Za-z_]\w*)\s*=\s*([A-Za-z_]\w*)\s*\(", re.M)
WRITTEN = re.compile(r"\bif\s*\(\s*(?:\(\s*)+([A-Za-z_]\w*)\s*=\s*([A-Za-z_]\w*)\s*\(")
KEYWORDS = {"return", "else", "do", "goto", "case", "default", "sizeof", "typedef"}
ADMITTED = {"int", "long", "long int", "signed", "signed int", "long long", "long long int",
            "const int", "const long"}


def declared_type(text, name, before):
    """The specifiers of the nearest declaration of `name` before `before`."""
    pattern = re.compile(
        rf"(?:^|[;{{}}(,])\s*((?:[A-Za-z_]\w*\s+)+)\**\s*{re.escape(name)}\s*(?:[;=,)\[])", re.M)
    found = None
    for match in pattern.finditer(text, 0, before):
        words = match.group(1).split()
        if KEYWORDS & set(words) or words[-1] in {"return", "if", "while"}:
            continue
        found = " ".join(words)
    return found


def main() -> int:
    tree = pathlib.Path(sys.argv[1])
    declared = set(pathlib.Path(sys.argv[2]).read_text().split())
    texts = {}
    for path in sorted(tree.rglob("*.c")):
        if path.is_file():
            texts[path] = COMMENT.sub(blank, path.read_text(errors="replace"))
    helpers = literal_helpers(texts.values())
    counts, sites = collections.Counter(), []
    for path, text in texts.items():
        for form, regex in (("stored", STORED), ("written", WRITTEN)):
            for match in regex.finditer(text):
                name, callee = match.group(1), match.group(2)
                if name in KEYWORDS or not (callee in declared or callee in helpers):
                    continue
                close = close_of(text, match.end() - 1)
                if close is None:
                    continue
                if form == "stored":
                    rest = text[close + 1:]
                    tested = re.match(r"\s*;\s*if\s*\(", rest)
                    if not tested:
                        continue
                    if_close = close_of(rest, tested.end() - 1)
                    if if_close is None or not re.search(
                            rf"\b{name}\b", rest[tested.end():if_close]):
                        continue
                spelling = declared_type(text, name, match.start(1)) or "?"
                counts[(form, spelling)] += 1
                sites.append({
                    "form": form,
                    "source": "declared" if callee in declared else "literal-helper",
                    "file": str(path.relative_to(tree)),
                    "line": text.count("\n", 0, match.start(1)) + 1,
                    "name": name, "callee": callee, "type": spelling,
                    "lexically_int_or_wider": spelling in ADMITTED,
                })
    print(json.dumps({
        "by_form_and_type": {f"{f} {t}": n for (f, t), n in sorted(counts.items())},
        "sites": sites,
    }, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
