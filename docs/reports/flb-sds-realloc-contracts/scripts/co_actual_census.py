#!/usr/bin/env python3
"""co_actual_census.py TREE -- FLB-SDS-REALLOC-CONTRACTS: a lexical census of
the calls to the declared reallocators (`realloc`, `rd_realloc`,
`cfl_sds_cat`, `curl_slist_append`, `flb_sds_cat`, `flb_sds_copy`,
`flb_sds_increase`) in TREE's C files whose first actual is a plain name that
another actual mentions outside a parenthesised `sizeof` operand and not as
a member name after `->` or `.`: the calls
gateway rule 109 refuses where that name holds one tracked identity (an
alias by another name is not seen here). src/flb_sds.c's own bodies are
listed too. A lexical reading, not the gateway's."""
import json
import pathlib
import re
import sys

NAMES = ["realloc", "rd_realloc", "cfl_sds_cat", "curl_slist_append", "flb_sds_cat",
         "flb_sds_copy", "flb_sds_increase"]
CALL = re.compile(r"(?<![\w.>])(" + "|".join(NAMES) + r")\s*\(")
TOKEN = re.compile(r"[A-Za-z_]\w*|\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*'|\S")


def actuals(text, open_at):
    depth, at, start, out = 0, open_at, open_at + 1, []
    while at < len(text):
        ch = text[at]
        if ch in "\"'":
            end = TOKEN.match(text, at)
            at = end.end() if end else at + 1
            continue
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                out.append(text[start:at])
                return out
        elif ch == "," and depth == 1:
            out.append(text[start:at])
            start = at + 1
        at += 1
    return None


def evaluated(actual):
    tokens = TOKEN.findall(actual)
    names, at = [], 0
    while at < len(tokens):
        if tokens[at] == "sizeof" and at + 1 < len(tokens) and tokens[at + 1] == "(":
            depth, at = 0, at + 1
            while at < len(tokens):
                depth += tokens[at] == "("
                depth -= tokens[at] == ")"
                if depth == 0:
                    break
                at += 1
            at += 1
            continue
        # A member name after `->` or `.` names no variable.
        if re.fullmatch(r"[A-Za-z_]\w*", tokens[at]) and not (
                (at > 0 and tokens[at - 1] == ".")
                or (at > 1 and tokens[at - 2:at] == ["-", ">"])):
            names.append(tokens[at])
        at += 1
    return names


def main() -> int:
    tree = pathlib.Path(sys.argv[1])
    rows = []
    for path in sorted(tree.rglob("*.c")):
        rel = str(path.relative_to(tree))
        if rel.startswith(("build/", "tests/")):
            continue
        text = path.read_text(errors="replace")
        for match in CALL.finditer(text):
            args = actuals(text, match.end() - 1)
            if not args or len(args) < 2:
                continue
            first = args[0].strip()
            if not re.fullmatch(r"[A-Za-z_]\w*", first):
                continue
            if any(first in evaluated(a) for a in args[1:]):
                line = text.count("\n", 0, match.start()) + 1
                rows.append({"file": rel, "line": line, "callee": match.group(1),
                             "call": " ".join(text[match.start():match.end() + sum(len(a) + 1 for a in args)].split())[:160]})
    json.dump({"calls": len(rows), "rows": rows}, sys.stdout, indent=1)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
