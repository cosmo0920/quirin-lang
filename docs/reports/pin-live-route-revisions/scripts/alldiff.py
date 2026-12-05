#!/usr/bin/env python3
"""alldiff.py <rev> <pincheck-log>...: run fdiff for every not-in-force entry at <rev>."""
import re, subprocess, sys

rev = sys.argv[1]
seen = set()
for log in sys.argv[2:]:
    text = open(log).read()
    if f"at git {rev}" not in text.splitlines()[0]:
        continue
    for line in text.splitlines():
        m = re.match(r"  x (\S+): .*differs in ([^)]*)\)", line)
        if m and m.group(1) not in seen:
            seen.add(m.group(1))
            files = [f.strip() for f in m.group(2).split(",")]
            subprocess.run([sys.executable, __import__("os").path.join(__import__("os").path.dirname(__file__), "fdiff.py"), rev, m.group(1)] + files)
