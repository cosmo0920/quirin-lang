#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Static census of the spellings card FQ75-OTHER-ADJACENCY-WRITE-READERS reads.

    write_form_census.py <fluent-bit tree> <providers dir>

Reads `.c`/`.h` files under the tree (comments and literals blanked, macros not
expanded; the macros that write a parameter in parentheses are listed by card
FQ-75's census). It prints, as JSON:

* `groups`: every parenthesised write of one name, `( x ) = …`, `( x ) op= …`,
  `( x ) ++`, `++ ( x )`, outside a `#define`;
* `members`: every write of a `flags` or `is_threaded` member spelled around
  its expression, `( b->f ) op …`, `++ b->f`, outside a `#define`;
* `callbacks`: for each contract stating a checked callback clause, its
  definitions in the tree and the formals the clause names that the body
  writes in a spelling rule 13y's check missed.
"""

import json
import re
import sys
from pathlib import Path

BLANK = re.compile(r'/\*.*?\*/|//[^\n]*|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'', re.S)
DEFINE = re.compile(r"^[ \t]*#(?:[^\n\\]|\\.|\\\n)*", re.M)
OPS = r"(?:(?:[-+*/%&|^]|<<|>>)?=(?!=)|\+\+|--)"
GROUP = re.compile(rf"(?<![\w)\]])\(\s*\(*\s*([A-Za-z_]\w*)\s*\)+\s*{OPS}|\)\s*\(\s*([A-Za-z_]\w*)\s*\)\s*{OPS}|(?:\+\+|--)\s*\(+\s*([A-Za-z_]\w*)\s*\)")
MEMBER = re.compile(rf"\(\s*[\w>.\[\]-]+(?:->|\.)(?:flags|is_threaded)\s*\)\s*{OPS}|(?:\+\+|--)\s*\(*[\w>.\[\]-]+(?:->|\.)(?:flags|is_threaded)\b")


def blank(text):
    keep = lambda m: re.sub(r"[^\n]", " ", m.group(0))
    return DEFINE.sub(keep, BLANK.sub(keep, text))


def close_of(text, at, pair):
    depth = 0
    for index in range(at, len(text)):
        depth += (text[index] == pair[0]) - (text[index] == pair[1])
        if depth == 0:
            return index
    return None


def contracts(providers):
    found = {}
    for path in sorted(Path(providers).glob("*/contracts/**/*.qv")):
        text = re.sub(r"//[^\n]*", "", path.read_text())
        for m in re.finditer(r"extern fn (\w+)\s*\((.*?)\)\s*(?:->[^\n]*)?\s*contract\s*\{(.*?)\n?\};", text, re.S):
            clauses = re.findall(r"resource_callback_(?:invoked|registered)\w*\(([^)]*)\)", m[3])
            if clauses:
                order = re.findall(r"(\w+)\s*:", m[2])
                used = {w for c in clauses for w in re.findall(r"\w+", c)}
                found[m[1]] = [i for i, name in enumerate(order) if name in used]
    return found


def main(tree, providers):
    tree = Path(tree)
    stated = contracts(providers)
    out = {"files": 0, "contracts_with_a_callback_clause": len(stated), "groups": [], "members": [],
           "definitions": 0, "callbacks": []}
    heads = re.compile(r"\b(" + "|".join(map(re.escape, sorted(stated))) + r")\s*\(") if stated else None
    for path in sorted(p for p in tree.rglob("*") if p.suffix in (".c", ".h") and p.is_file()):
        text = blank(path.read_text(errors="replace"))
        out["files"] += 1
        where = lambda at: f"{path.relative_to(tree)}:{text.count(chr(10), 0, at) + 1}"
        for m in GROUP.finditer(text):
            out["groups"].append(f"{where(m.start())} {' '.join(m.group(0).split())}")
        for m in MEMBER.finditer(text):
            out["members"].append(f"{where(m.start())} {' '.join(m.group(0).split())}")
        for m in heads.finditer(text) if heads else ():
            end = close_of(text, m.end() - 1, "()")
            if end is None:
                continue
            brace = re.match(r"\s*\{", text[end + 1:])
            if not brace:
                continue
            stop = close_of(text, end + brace.end(), "{}")
            if stop is None:
                continue
            out["definitions"] += 1
            body = text[end + 1:stop]
            depth, group, groups = 0, "", []
            for c in text[m.end():end]:
                depth += (c in "([") - (c in ")]")
                if c == "," and depth == 0:
                    groups.append(group)
                    group = ""
                else:
                    group += c
            groups.append(group)
            for index in stated[m[1]]:
                if index >= len(groups):
                    continue
                pointer = re.search(r"\(\s*\*\s*(\w+)\s*\)", groups[index])
                words = re.findall(r"[A-Za-z_]\w*", groups[index])
                name = pointer[1] if pointer else (words[-1] if words else None)
                if not name:
                    continue
                missed = re.search(
                    rf"(?<![\w.>])\(*\s*{name}\s*\)*\s*(?:(?:[-+*/%&|^]|<<|>>)=|\+\+|--)"
                    rf"|(?:\+\+|--)\s*\(*\s*{name}\b(?!\s*(?:->|\.|\[))|\(\s*{name}\s*\)\s*=(?!=)|&\s*\(\s*{name}\s*\)(?!\s*(?:->|\.))",
                    body)
                if missed:
                    out["callbacks"].append(f"{where(m.start())} {m[1]}: {name}: {' '.join(missed.group(0).split())}")
    print(json.dumps(out, indent=2, sort_keys=True))


if __name__ == "__main__":
    main(*sys.argv[1:])
