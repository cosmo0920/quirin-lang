#!/usr/bin/env python3
"""Card R130-INSTANCE-TRAIT probe: the call sites of flb_output_new and
flb_filter_new (definitions excluded) under src/ and plugins/ of each tree
given, with the source line of each call. Usage: call_sites.py TREE..."""
import pathlib
import re
import sys

CALL = re.compile(r"\b(flb_output_new|flb_filter_new)\s*\(")
DEFINITION = re.compile(r"^struct flb_(output|filter)_instance \*flb_(output|filter)_new\(")

for tree in sys.argv[1:]:
    root = pathlib.Path(tree)
    print(f"== {tree}")
    counts = {}
    for path in sorted(list((root / "src").rglob("*.c")) + list((root / "plugins").rglob("*.c"))):
        for number, line in enumerate(path.read_text(errors="replace").splitlines(), 1):
            if DEFINITION.match(line):
                print(f"definition {path.relative_to(root)}:{number}")
                continue
            for match in CALL.finditer(line):
                name = match.group(1)
                counts.setdefault(name, set()).add(str(path.relative_to(root)))
                print(f"call {name} {path.relative_to(root)}:{number}: {line.strip()}")
    for name in sorted(counts):
        print(f"total {name}: files {len(counts[name])}")
