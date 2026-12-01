#!/usr/bin/env python3
"""census.py REPORT.json CHECKOUT -- DERIVED-BASE-CAST-READING: every leaf
`derived result of `F` from an unmodeled base expression` of a `current`
report, with the call's source text and its actuals' shapes, then the counts
by callee and by base shape and the rows each leaf blocks alone. A lexical
reading of the source line (and the next four, for a call split across
lines); the shape of each actual that is not a plain place is classified:
member address `&P->m`, address of a member of a named object `&s.m`, cast
`(T *)x`, subscript, call, arithmetic, other."""
import collections
import json
import pathlib
import re
import sys

PLACE = re.compile(r"^[A-Za-z_]\w*(\s*(\.|->)\s*[A-Za-z_]\w*|\s*\[\s*\d+\s*\])*$")


def actuals(text, callee):
    at = re.search(r"\b" + re.escape(callee) + r"\s*\(", text)
    if not at:
        return None
    depth, start, out = 0, at.end(), []
    for index in range(at.end() - 1, len(text)):
        ch = text[index]
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth -= 1
            if depth == 0:
                out.append(text[start:index].strip())
                return out
        elif ch == "," and depth == 1:
            out.append(text[start:index].strip())
            start = index + 1
    return None


def shape(actual):
    a = actual.strip()
    while a.startswith("(") and a.endswith(")") and a.count("(") == 1:
        a = a[1:-1].strip()
    if PLACE.match(a) or a.startswith('"'):
        return None
    if re.match(r"^&\s*[A-Za-z_]\w*$", a):
        return None
    if a.startswith("&"):
        rest = a[1:].strip().strip("()")
        if "->" in rest and PLACE.match(rest):
            return "member-address &P->m"
        if "->" not in rest and PLACE.match(rest):
            return "member-address-of-object &s.m"
        if "[" in rest:
            return "address-of-subscript"
        return "address-other"
    if re.match(r"^\(\s*[A-Za-z_][\w\s]*\*+\s*\)", a):
        rest = re.sub(r"^\(\s*[A-Za-z_][\w\s]*\*+\s*\)", "", a).strip()
        if PLACE.match(rest):
            return "cast-of-place (T *)p"
        if rest.startswith("&"):
            return "cast-of-address (T *)&x"
        return "cast-other"
    if a.startswith("(") and re.search(r"\)\s*[A-Za-z_(&]", a):
        return "cast-other"
    if re.search(r"[A-Za-z_]\w*\s*\(", a):
        return "call"
    if "[" in a:
        return "subscript"
    if re.search(r"[+\-]", a):
        return "arithmetic"
    return "other"


def main() -> int:
    data = json.load(open(sys.argv[1]))
    checkout = pathlib.Path(sys.argv[2])
    leaves, rows_alone = [], collections.Counter()
    for unit in data["units"]:
        for function in unit.get("functions", []):
            diags = function.get("diagnostics", [])
            hits = [d for d in diags if "unmodeled base expression" in d["description"]]
            for hit in hits:
                callee = re.search(r"`([^`]+)`", hit["description"]).group(1)
                # The leaf's `origin` is FILE:LINE in the checkout (its `line`
                # is the preprocessed unit's).
                origin, _, number = hit.get("origin", "").rpartition(":")
                try:
                    lines = (checkout / origin).read_text(errors="replace").splitlines()
                    text = " ".join(lines[int(number) - 1:int(number) + 4])
                except (OSError, IndexError, ValueError):
                    text = ""
                args = actuals(text, callee) or []
                shapes = sorted({s for s in map(shape, args) if s}) or ["unread"]
                leaves.append({
                    "file": unit["file"], "function": function["function"],
                    "status": function["status"], "origin": hit.get("origin"), "callee": callee,
                    "actuals": args, "shapes": shapes, "alone": len(diags) == len(hits),
                })
    for leaf in leaves:
        print(json.dumps(leaf))
    print("== leaves", len(leaves))
    print("== by callee", dict(collections.Counter(l["callee"] for l in leaves).most_common()))
    print("== by shape", dict(collections.Counter(s for l in leaves for s in l["shapes"]).most_common()))
    print("== rows blocked by these leaves alone, by shape",
          dict(collections.Counter(s for l in leaves if l["alone"] for s in l["shapes"]).most_common()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
