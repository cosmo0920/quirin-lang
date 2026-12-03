#!/usr/bin/env python3
"""probe.py REPORT -- STD-MODULES-LIBC-CONTRACTS: the rows of one `current`
report that name `call to uncontracted function` for a libc function the
standard modules' emitted C calls, per callee: (function, callee) pairs, the
functions, and those whose every diagnostic is such a leaf for the card's
declared names (`sole`). Prints JSON."""
import collections
import json
import sys

DECLARED = ["fwrite", "htons", "pthread_equal", "sched_yield", "thrd_equal", "thrd_yield"]
UNDECLARED = ["socketpair", "atexit", "pthread_create", "pthread_mutex_init",
              "pthread_mutex_destroy", "thrd_create", "thrd_join", "mtx_init", "mtx_destroy"]
LEAF = "call to uncontracted function `{}`"


def main() -> int:
    data = json.load(open(sys.argv[1]))
    out = {"declared": {}, "undeclared": {}}
    sole = []
    pairs = collections.defaultdict(list)
    for unit in data["units"]:
        for function in unit["functions"]:
            descriptions = [d["description"] for d in function["diagnostics"]]
            named = set()
            for callee in DECLARED + UNDECLARED:
                if any(d.startswith(LEAF.format(callee)) for d in descriptions):
                    pairs[callee].append(f"{unit['file']}::{function['function']}")
                    named.add(callee)
            if named & set(DECLARED) and all(
                    any(d.startswith(LEAF.format(c)) for c in DECLARED) for d in descriptions):
                sole.append({"row": f"{unit['file']}::{function['function']}",
                             "status": function["status"], "callees": sorted(named)})
    for callee in DECLARED:
        out["declared"][callee] = sorted(pairs[callee])
    for callee in UNDECLARED:
        out["undeclared"][callee] = sorted(pairs[callee])
    out["sole_declared"] = sole
    print(json.dumps(out, indent=1, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
