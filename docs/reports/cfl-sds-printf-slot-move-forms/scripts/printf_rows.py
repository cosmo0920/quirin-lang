#!/usr/bin/env python3
"""printf_rows.py CHECKOUT REPORT -- CFL-SDS-PRINTF-SLOT-MOVE-FORMS probe: in
one `current` report, every row of a unit that calls one of the card's four
callees (cfl_sds_printf, flb_sds_printf, flb_sds_cat_utf8, flb_sds_snprintf),
with its status and leaves, and the calls (file:line, trailing-argument count,
whether the result is bound) the checkout's source spells in that unit. Status
totals for the whole report are included."""
import collections
import json
import re
import sys

CALLEES = ("cfl_sds_printf", "flb_sds_printf", "flb_sds_cat_utf8", "flb_sds_snprintf")
NAMED = {"cfl_sds_printf": 2, "flb_sds_printf": 2, "flb_sds_cat_utf8": 3, "flb_sds_snprintf": 3}
CALL = re.compile(r"\b(" + "|".join(CALLEES) + r")\s*\(")


def actuals(text, open_at):
    depth, start, out, quote = 0, open_at + 1, [], None
    i = open_at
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
                out.append(text[start:i].strip())
                return out, i
        elif c == "," and depth == 1:
            out.append(text[start:i].strip())
            start = i + 1
        i += 1
    return out, i


def calls(checkout, path):
    try:
        text = open(f"{checkout}/{path}", encoding="utf-8", errors="replace").read()
    except OSError:
        return []
    found = []
    for match in CALL.finditer(text):
        line = text.count("\n", 0, match.start()) + 1
        args, _ = actuals(text, match.end() - 1)
        head = text[text.rfind("\n", 0, match.start()) + 1:match.start()].strip()
        found.append({
            "line": line,
            "callee": match.group(1),
            "trailing": max(0, len(args) - NAMED[match.group(1)]),
            "bound": head.endswith("=") or head.startswith("return") or head.endswith("("),
            "slot": args[0] if args else "",
        })
    return found


def main() -> int:
    checkout, report = sys.argv[1], sys.argv[2]
    data = json.load(open(report))
    status = collections.Counter()
    units = []
    for unit in data["units"]:
        for function in unit["functions"]:
            status[function["status"]] += 1
        spelled = calls(checkout, unit["file"])
        if not spelled:
            continue
        units.append({
            "file": unit["file"],
            "calls": spelled,
            "rows": [
                {
                    "function": f["function"],
                    "status": f["status"],
                    "leaves": sorted(d["description"] for d in f["diagnostics"]),
                }
                for f in unit["functions"]
            ],
        })
    json.dump({"status": dict(sorted(status.items())), "units": units}, sys.stdout, indent=1)
    print()
    return 0


if __name__ == "__main__":
    sys.exit(main())
