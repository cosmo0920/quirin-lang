"""Scan a Fluent Bit tree for `MOVER(&L, ...)` calls whose other actuals name L."""
import pathlib
import re
import sys

root = pathlib.Path(sys.argv[1])
movers = ("cfl_sds_cat_safe", "cfl_sds_printf", "sds_cat_safe")
pat = re.compile(r"\b(" + "|".join(movers) + r")\s*\(\s*&\s*([A-Za-z_]\w*)\s*,([^;]*)")
calls = hits = 0
for path in root.rglob("*.[ch]"):
    try:
        text = path.read_text(errors="replace")
    except OSError:
        continue
    for m in pat.finditer(text):
        calls += 1
        rest = re.sub(r'"(\\.|[^"\\])*"', '""', m.group(3))
        if re.search(r"\b" + re.escape(m.group(2)) + r"\b", rest):
            hits += 1
            print("HIT", path.relative_to(root), m.group(0)[:160])
print("calls", calls, "hits", hits)
