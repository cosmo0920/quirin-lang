#!/usr/bin/env python3
"""suite_census_diff.py BASE.jsonl TIP.jsonl -- card FORGET-PUBLISHED-STALE-MARK:
compare two gateway-suite QCORE_MARK_CENSUS streams. Each marked exit line is
reduced to (test, function, exit line, acquisition line, witnessed,
claimable, leaves); `held` (whether an iterate held a report, rule 6's
schedule-read fact) is reported separately. Prints totals and, per test, the
multiset of reduced lines that differ."""
import collections
import json
import sys


def lines(path):
    reduced = collections.Counter()
    held = collections.Counter()
    total = 0
    for line in open(path):
        record = json.loads(line)
        if "probe" in record:
            continue
        total += 1
        key = (
            record["test"], record["function"], record["exit_line"],
            record["acquisition_line"], record["witnessed"], record["claimable"],
            json.dumps(record["leaves"], sort_keys=True),
        )
        reduced[key] += 1
        held[(record["test"], record["held"])] += 1
    return total, reduced, held


def main() -> int:
    base_total, base, _ = lines(sys.argv[1])
    tip_total, tip, _ = lines(sys.argv[2])
    changed = collections.defaultdict(list)
    for key in sorted(set(base) | set(tip)):
        if base[key] != tip[key]:
            changed[key[0]].append({
                "function": key[1], "exit_line": key[2], "acquisition_line": key[3],
                "witnessed": key[4], "claimable": key[5], "leaves": json.loads(key[6]),
                "base": base[key], "tip": tip[key],
            })
    print(json.dumps({
        "base_lines": base_total,
        "tip_lines": tip_total,
        "tests_with_changed_lines": len(changed),
        "changed": changed,
    }, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
