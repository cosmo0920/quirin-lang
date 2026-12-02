#!/usr/bin/env python3
"""leaves.py REPORT -- RELATIONAL-STORED-RETURN-OBJECT-TYPE: one route
report's `relational-untested` leaves, and every leaf of rule 11r(11)'s
object-type refusal (`is tested through`), as JSON: the leaf counts and each
11r(11) leaf with its unit, function and row status."""
import collections
import json
import sys


def main() -> int:
    data = json.load(open(sys.argv[1]))
    untested, objects = collections.Counter(), []
    for unit in data["units"]:
        for function in unit["functions"]:
            for leaf in function.get("diagnostics", []):
                text = leaf.get("description", "")
                if "relational-untested" not in text:
                    continue
                untested[text.split("`")[1] if "`" in text else text] += 1
                if "is tested through" in text:
                    objects.append({"file": unit["file"], "function": function["function"],
                                    "status": function["status"], "line": leaf.get("line"),
                                    "leaf": text})
    print(json.dumps({"relational_untested_by_callee": dict(sorted(untested.items())),
                      "relational_untested_leaves": sum(untested.values()),
                      "object_type_leaves": objects}, indent=1, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
