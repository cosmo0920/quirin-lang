#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FQ-38: where the corpus's `rd_kafka_crash` calls end their paths.

Usage: crash_path_ends.py PARITY.jsonl ARBITER_PATH_ENDS.txt

Reads the parity stream of one pinned corpus run (QCORE_TYPED_PATH_PARITY)
and counts, de-duplicated by (source digest, function, line), the
`rd_kafka_crash` consultations of rule 11o's statement hook
(`call-exit-statement`) and of rule 15y's CFG settlement (`no-return-node`),
by decision and resolution. It then checks the 26 functions
CONTRACT-NORETURN-AND-BORROWED-TAILS's arbiter listed as holding a crash
statement outside the hook (`moved_but_not_holding` of its
`artifacts/after/path-ends-corpus.txt`): each must hold a rule 15y row, and
no rule 15y row may be anything but a path end.
"""
import collections
import json
import sys


def main() -> int:
    hook, settled = {}, {}
    for line in open(sys.argv[1], encoding="utf-8"):
        if "rd_kafka_crash" not in line:
            continue
        row = json.loads(line)
        key = (row.get("source_sha256"), row.get("function"), row.get("line"))
        if row.get("position") == "call-exit-statement" and row.get("callee") == "rd_kafka_crash":
            hook[key] = (row.get("decision"), row.get("resolution"))
        elif row.get("position") == "no-return-node" and "rd_kafka_crash" in row.get("callees", []):
            settled[key] = (row.get("decision"), row.get("resolution"), row.get("whole_discarded_call"))
    arbiter = json.load(open(sys.argv[2], encoding="utf-8"))
    targets = set(arbiter["moved_but_not_holding"])
    settled_functions = {key[1] for key in settled}
    hook_functions = {key[1] for key in hook}
    result = {
        "hook_rows": len(hook),
        "hook_functions": len(hook_functions),
        "hook_decisions": dict(collections.Counter(f"{d}/{r}" for d, r in hook.values())),
        "settled_rows": len(settled),
        "settled_functions": len(settled_functions),
        "settled_decisions": dict(collections.Counter(
            f"{d}/{r}/whole={w}" for d, r, w in settled.values())),
        "target_functions": len(targets),
        "targets_settled": len(targets & settled_functions),
        "targets_without_settled_row": sorted(targets - settled_functions),
        "targets_settled_rows": sum(1 for key in settled if key[1] in targets),
        "settled_outside_targets": sorted(settled_functions - targets),
    }
    print(json.dumps(result, indent=1, sort_keys=True))
    ok = (not result["targets_without_settled_row"]
          and all(d == "PathEnd" for d, _, _ in settled.values()))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
