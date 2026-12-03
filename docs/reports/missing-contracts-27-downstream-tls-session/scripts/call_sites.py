#!/usr/bin/env python3
"""call_sites.py ROOT NAME... -- static call-site lines (regex `NAME(`, comment
lines included, definition lines starting with a type keyword excluded) and
the files holding them, over ROOT's `src/` and `plugins/` `.c` files. A
measurement of call frequency, not a safety claim."""
import os
import re
import sys

root = sys.argv[1]
names = sys.argv[2:]
defn = re.compile(r'^(struct |int |void |static |const |extern )')
res = {n: [0, set()] for n in names}
for sub in ("src", "plugins"):
    for dp, _, fs in os.walk(os.path.join(root, sub)):
        for f in fs:
            if not f.endswith(".c"):
                continue
            p = os.path.join(dp, f)
            try:
                lines = open(p, errors="replace").read().splitlines()
            except OSError:
                continue
            for line in lines:
                for n in names:
                    if re.search(r'\b%s\s*\(' % n, line) and not defn.match(line):
                        res[n][0] += 1
                        res[n][1].add(os.path.relpath(p, root))
for n in names:
    print(n, "%d/%d" % (res[n][0], len(res[n][1])), " ".join(sorted(res[n][1])))
