#!/usr/bin/env python3
"""census.py CHECKOUT -- SLOT-POINTEE-RESULT-STORED-BACK probe: every call of
a slot pointee mover (flb_sds_printf, cfl_sds_printf, flb_sds_cat_utf8) in the
checkout's .c files, classified by how its result is used. A lexical census
(no preprocessing), for sizing only: the measured routes are the evidence.

Shapes:
  discarded            the call is a whole expression statement
  stored-back-tested   R = f(&L, ...); ... a null test of R ...; L = R;
  stored-back-untested R = f(&L, ...); L = R; with no null test of R between
  bound-not-stored     R = f(&L, ...); R never stored into L in the window
  bound-to-slot        L = f(&L, ...)
  bound-other-slot     R = f(S, ...), S not `&NAME` (a member slot, a formal)
  other                tested in place, returned, stored through a place, ...

The window after a bound call is the rest of the enclosing function (up to a
`}` in column 0), capped at 60 lines; the store is the first `L = R;` in it."""
import collections
import json
import os
import re
import sys

CALLEES = ("flb_sds_printf", "cfl_sds_printf", "flb_sds_cat_utf8")
CALL = re.compile(r"\b(" + "|".join(CALLEES) + r")\s*\(")
IDENT = r"[A-Za-z_]\w*"


def first_actual(text, open_at):
    depth, quote, i = 0, None, open_at
    while i < len(text):
        c = text[i]
        if quote:
            if c == "\\":
                i += 1
            elif c == quote:
                quote = None
        elif c in "\"'":
            quote = c
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
            if depth == 0:
                return text[open_at + 1:i].strip(), i
        elif c == "," and depth == 1:
            return text[open_at + 1:i].strip(), i
        i += 1
    return "", i


def statement_end(text, at):
    depth, quote, i = 0, None, at
    while i < len(text):
        c = text[i]
        if quote:
            if c == "\\":
                i += 1
            elif c == quote:
                quote = None
        elif c in "\"'":
            quote = c
        elif c == "(":
            depth += 1
        elif c == ")":
            depth -= 1
        elif c == ";" and depth == 0:
            return i + 1
        i += 1
    return i


def window(text, start):
    """The text from `start` to the end of the enclosing function (a `}` in
    column 0), capped at 60 lines."""
    end = text.find("\n}", start)
    end = len(text) if end < 0 else end
    cut = start
    for _ in range(60):
        nl = text.find("\n", cut + 1)
        if nl < 0 or nl >= end:
            return text[start:end]
        cut = nl
    return text[start:cut]


def classify(text, match):
    line_start = text.rfind("\n", 0, match.start()) + 1
    head = text[line_start:match.start()]
    # Join a head split over the previous line (`tmp =\n  f(...)`).
    if not head.strip():
        prev = text.rfind("\n", 0, line_start - 1) + 1
        head = text[prev:match.start()]
    slot, _ = first_actual(text, match.end() - 1)
    bound = re.search(r"(?:^|[;{}\s])(" + IDENT + r")\s*=\s*$", head)
    if not bound:
        if re.search(r"(?:^|[;{}])\s*$", head):
            return "discarded", slot
        return "other", slot
    result = bound.group(1)
    before = head[:bound.start(1)]
    if re.search(r"(->|\.|\]|\*)\s*$", before):
        return "other", slot
    local = re.fullmatch(r"&\s*(" + IDENT + r")", slot)
    if not local:
        return "bound-other-slot", slot
    name = local.group(1)
    if name == result:
        return "bound-to-slot", slot
    end = statement_end(text, match.end() - 1)
    rest = window(text, end)
    store = re.search(r"(?<![\w>.])" + re.escape(name) + r"\s*=\s*" + re.escape(result) + r"\s*;", rest)
    if not store:
        return "bound-not-stored", slot
    between = rest[:store.start()]
    test = re.search(
        r"if\s*\(\s*(!\s*" + re.escape(result) + r"\b|" + re.escape(result)
        + r"\s*==\s*NULL|NULL\s*==\s*" + re.escape(result) + r")",
        between,
    )
    return ("stored-back-tested" if test else "stored-back-untested"), slot


def main() -> int:
    checkout = sys.argv[1]
    shapes = collections.Counter()
    by_callee = collections.defaultdict(collections.Counter)
    files = collections.defaultdict(collections.Counter)
    sites = []
    for root, _, names in os.walk(checkout):
        if "/.git" in root:
            continue
        for file in sorted(names):
            if not file.endswith(".c"):
                continue
            path = os.path.join(root, file)
            rel = os.path.relpath(path, checkout)
            try:
                text = open(path, encoding="utf-8", errors="replace").read()
            except OSError:
                continue
            for match in CALL.finditer(text):
                # Skip the definitions themselves.
                if re.search(r"\b(flb_sds_t|cfl_sds_t)\s*$", text[:match.start()].rstrip("\n ")[-40:]):
                    continue
                shape, slot = classify(text, match)
                scope = "tests" if rel.startswith("tests/") or "/tests/" in rel else "tree"
                shapes[(scope, shape)] += 1
                by_callee[match.group(1)][(scope, shape)] += 1
                files[rel][shape] += 1
                if shape.startswith("stored-back"):
                    sites.append({
                        "file": rel,
                        "line": text.count("\n", 0, match.start()) + 1,
                        "callee": match.group(1),
                        "slot": slot,
                        "shape": shape,
                    })
    out = {
        "shapes": {f"{scope}/{shape}": n for (scope, shape), n in sorted(shapes.items())},
        "by_callee": {
            callee: {f"{scope}/{shape}": n for (scope, shape), n in sorted(counts.items())}
            for callee, counts in sorted(by_callee.items())
        },
        "stored_back_sites": sites,
    }
    json.dump(out, sys.stdout, indent=1)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
