#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""handoff_rows.py REPORT -- HANDOFF-STORED-RETURN-OBJECT-TYPE: the rows of one
route report that rest on, or are refused by, rule 12m's direct-call
hand-off reading, as JSON.

* `site_rows`: the row of each function holding one of the four stored
  direct calls of a hand-off declaration the lexical census found (status
  and every hand-off leaf of the row).
* `handoff_leaves`: every leaf in the report naming a hand-off refusal
  (`callback-handoff-direct`, `callback-handoff-unbranched`), with its row.
* `object_type_leaves`: the subset naming the amended reading's object-type
  refusal (`is tested through` / `result is tested through`).
"""
import collections
import json
import sys

SITES = {
    "rd_kafka_q_serve_rkmessages",
    "rd_kafka_consume0",
    "rd_kafka_consumer_close0",
    "rd_kafka_background_queue_serve",
}
KEYS = ("callback-handoff-direct", "callback-handoff-unbranched")


def main() -> int:
    data = json.load(open(sys.argv[1]))
    sites, leaves, objects = [], [], []
    counts = collections.Counter()
    for unit in data["units"]:
        for function in unit["functions"]:
            mine = []
            for leaf in function.get("diagnostics", []):
                text = leaf.get("description", "")
                if any(key in text for key in KEYS):
                    entry = {"file": unit["file"], "function": function["function"],
                             "status": function["status"], "line": leaf.get("line"),
                             "leaf": text}
                    leaves.append(entry)
                    mine.append(text)
                    counts[next(key for key in KEYS if key in text)] += 1
                    if "tested through" in text:
                        objects.append(entry)
            if function["function"] in SITES:
                sites.append({"file": unit["file"], "function": function["function"],
                              "status": function["status"], "handoff_leaves": mine})
    print(json.dumps({"site_rows": sites, "handoff_leaf_counts": dict(counts),
                      "handoff_leaves": leaves, "object_type_leaves": objects},
                     indent=1, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main())
