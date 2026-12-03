#!/usr/bin/env python3
"""census.py REPORT -- RELATIONAL-REFUSAL-PROVISIONAL-LEAK: every row of a
full resource report whose leaves hold a relational refusal (rule 11r's
`relational-untested` / `relational-withdrawn`, rule 12m's
`callback-handoff-direct`) and also a violation leaf (any category but
`unsupported` and `unknown_alias`), as JSON lines with its leaves; then the
count of rows with a relational refusal at all, and of those with a
violation."""
import collections
import json
import sys

MARKERS = ("relational-untested", "relational-withdrawn", "callback-handoff-direct")
NOT_VIOLATIONS = {"unsupported", "unknown_alias"}


def main() -> int:
    data = json.load(open(sys.argv[1]))
    refused = with_violation = 0
    for unit in data["units"]:
        seen = collections.Counter()
        for function in unit["functions"]:
            seen[function["function"]] += 1
            leaves = function.get("diagnostics", [])
            texts = [d.get("description", "") for d in leaves]
            if not any(marker in text for text in texts for marker in MARKERS):
                continue
            refused += 1
            violations = [d for d in leaves if d.get("category") not in NOT_VIOLATIONS]
            if not violations:
                continue
            with_violation += 1
            print(json.dumps({
                "file": unit["file"], "function": function["function"],
                "occurrence": seen[function["function"]], "status": function["status"],
                "leaves": [f"{d.get('origin', d.get('line'))}: {d.get('category')}: {d.get('description')}"
                           for d in leaves],
            }, sort_keys=True))
    print(json.dumps({"rows_with_relational_refusal": refused,
                      "of_which_with_a_violation_leaf": with_violation}, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
