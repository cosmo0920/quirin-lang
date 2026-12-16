#!/usr/bin/env python3
"""Card CB2-PLANNED-GUARD-NODES: a lexical source census of rule 11qc pairs
whose test carries a possible null leaf, so FQ-26 may lower it through a plan.

Input: a tree extracted with `git archive` from a Fluent Bit checkout (the
census never runs git). Scope: `src/` and `plugins/` `.c` files (vendored
`lib/` excluded). The reader is lexical and unpreprocessed, so it is an upper
bound on the analyser's admission: it cannot tell a pointer from an integer,
does not check frame protection (no `&NAME`) and does not expand macros.

A *guard* is an `if` statement at depth 1 of a function body (the outermost
block) whose condition is a pure conjunction in rule 11qc's G1 alphabet:
identifiers, integer literals, parentheses, `!` and comparisons, split on
top-level `&&`, no `||`, `?`, `,`, assignment, call, member, subscript,
dereference or arithmetic. An atom is a *null-leaf candidate* when it is
`NAME`, `!NAME` or `NAME == 0` / `NAME != 0` (a `NULL` spelling is a cast
after preprocessing and is outside G1). A guard is *planned* when it has at
least two conjuncts and one null-leaf candidate (FQ-26 hands only a
connective, never a single test, to the plan).

A *pair* is a guard `A` and a later guard `B` of the same body with every
conjunct of `B` a conjunct of `A` (G3, token for token), no operand of `B`
assigned between them (a lexical `NAME =`, `NAME op=`, `++`/`--`, `&NAME`),
and a body with no `goto`, `setjmp`, `volatile`, `__block` or `asm` (G5).
Counts: pairs by (A planned, B planned).

Usage: python3 -I census.py ROOT --out census.json
"""

from __future__ import annotations

import argparse
import json
import os
import re

TOKEN = re.compile(
    r"[A-Za-z_]\w*|0[xX][0-9a-fA-F]+[uUlL]*|\d+[uUlL]*|==|!=|<=|>=|&&|\|\||\+\+|--|->|"
    r"[-+*/%&|^<>]=|<<=|>>=|<<|>>|\S"
)
BODY_SHAPE = {
    "goto", "setjmp", "_setjmp", "sigsetjmp", "longjmp", "siglongjmp", "volatile",
    "__volatile", "__volatile__", "__block", "asm", "__asm", "__asm__",
}
KEYWORDS = {"if", "while", "for", "switch", "return", "sizeof", "do", "else"}
COMPARE = {"==", "!=", "<", "<=", ">", ">="}


def strip_comments(text):
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.S)
    text = re.sub(r"//[^\n]*", " ", text)
    text = re.sub(r'"(\\.|[^"\\])*"', '""', text)
    text = re.sub(r"'(\\.|[^'\\])*'", "''", text)
    return "\n".join(line for line in text.split("\n") if not line.lstrip().startswith("#"))


def tokens(text):
    return TOKEN.findall(text)


def match(toks, at, open_, close):
    depth = 0
    for index in range(at, len(toks)):
        if toks[index] == open_:
            depth += 1
        elif toks[index] == close:
            depth -= 1
            if depth == 0:
                return index
    return None


def functions(toks):
    """(name, body_start, body_end) for each top-level `NAME ( ... ) {`."""
    index, out = 0, []
    while index < len(toks):
        if toks[index] == "{":
            end = match(toks, index, "{", "}")
            if end is None:
                break
            if index > 0 and toks[index - 1] == ")":
                close = index - 1
                depth, at = 0, close
                while at >= 0:
                    if toks[at] == ")":
                        depth += 1
                    elif toks[at] == "(":
                        depth -= 1
                        if depth == 0:
                            break
                    at -= 1
                if at > 0 and re.match(r"[A-Za-z_]\w*$", toks[at - 1]) and toks[at - 1] not in KEYWORDS:
                    out.append((toks[at - 1], index, end))
            index = end + 1
        else:
            index += 1
    return out


def is_ident(text):
    return re.match(r"[A-Za-z_]\w*$", text) is not None


def is_int(text):
    return re.match(r"(0[xX][0-9a-fA-F]+|\d+)[uUlL]*$", text) is not None


def conjuncts(cond):
    """G1: the atoms of a pure conjunction, or None."""
    allowed = COMPARE | {"(", ")", "!", "&&"}
    for index, text in enumerate(cond):
        if not (text in allowed or is_ident(text) or is_int(text)):
            return None
        if is_ident(text) and index + 1 < len(cond) and cond[index + 1] == "(":
            return None
    atoms, depth, current = [], 0, []
    for text in cond:
        if text == "(":
            depth += 1
        elif text == ")":
            depth -= 1
        if text == "&&":
            if depth != 0:
                return None
            atoms.append(tuple(current))
            current = []
        else:
            current.append(text)
    atoms.append(tuple(current))
    if any(not atom for atom in atoms):
        return None
    return atoms


def null_leaf(atom):
    a = list(atom)
    if len(a) == 1 and is_ident(a[0]):
        return True
    if len(a) == 2 and a[0] == "!" and is_ident(a[1]):
        return True
    if len(a) == 3 and is_ident(a[0]) and a[1] in ("==", "!=") and a[2] == "0":
        return True
    return False


def operands(atoms):
    return {t for atom in atoms for t in atom if is_ident(t)}


def written(toks, names):
    out = set()
    for index, text in enumerate(toks):
        if text in names:
            nxt = toks[index + 1] if index + 1 < len(toks) else ""
            prev = toks[index - 1] if index > 0 else ""
            if nxt in {"=", "++", "--"} or re.match(r"^[-+*/%&|^]=$|^<<=$|^>>=$", nxt) or prev in {"++", "--", "&"}:
                out.add(text)
    return out


def guards(toks, start, end):
    """Depth-1 `if` statements of a body: (if_index, cond_end, atoms)."""
    out, depth, index = [], 0, start
    while index <= end:
        text = toks[index]
        if text == "{":
            depth += 1
        elif text == "}":
            depth -= 1
        elif text == "if" and depth == 1 and toks[index - 1] != "else":
            close = match(toks, index + 1, "(", ")")
            if close is None:
                break
            out.append((index, close, conjuncts(toks[index + 2 : close])))
        index += 1
    return out


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("root")
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    counts = {"files": 0, "functions": 0, "guards": 0, "planned_guards": 0}
    pairs = []
    for top in ("src", "plugins"):
        for dirpath, _, files in os.walk(os.path.join(args.root, top)):
            for name in sorted(files):
                if not name.endswith(".c"):
                    continue
                path = os.path.join(dirpath, name)
                rel = os.path.relpath(path, args.root)
                with open(path, encoding="utf-8", errors="replace") as handle:
                    toks = tokens(strip_comments(handle.read()))
                counts["files"] += 1
                for function, start, end in functions(toks):
                    counts["functions"] += 1
                    body = toks[start : end + 1]
                    found = [g for g in guards(toks, start, end) if g[2] is not None]
                    counts["guards"] += len(found)
                    planned = lambda atoms: len(atoms) >= 2 and any(null_leaf(a) for a in atoms)
                    counts["planned_guards"] += sum(1 for g in found if planned(g[2]))
                    if any(t in BODY_SHAPE for t in body):
                        continue
                    for j, (b_if, b_end, b_atoms) in enumerate(found):
                        names = operands(b_atoms)
                        for a_if, a_end, a_atoms in reversed(found[:j]):
                            if not all(atom in a_atoms for atom in b_atoms):
                                continue
                            if written(toks[a_if : b_end + 1], names):
                                continue
                            pairs.append({
                                "file": rel,
                                "function": function,
                                "first": " && ".join(" ".join(a) for a in a_atoms),
                                "second": " && ".join(" ".join(a) for a in b_atoms),
                                "first_planned": planned(a_atoms),
                                "second_planned": planned(b_atoms),
                            })
                            break
    by_kind = {}
    for pair in pairs:
        key = f"first_planned={pair['first_planned']},second_planned={pair['second_planned']}"
        by_kind[key] = by_kind.get(key, 0) + 1
    with open(args.out, "w", encoding="utf-8") as handle:
        json.dump({"counts": counts, "pairs_by_kind": by_kind, "pairs": pairs}, handle, indent=1, sort_keys=True)
        handle.write("\n")
    print(json.dumps({"counts": counts, "pairs_by_kind": by_kind}, sort_keys=True))


if __name__ == "__main__":
    main()
