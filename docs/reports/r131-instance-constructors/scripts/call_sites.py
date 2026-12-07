#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card R131-INSTANCE-CONSTRUCTORS probe: the call sites of the four
plugin-instance constructors (definitions excluded) under src/ and plugins/
of each source root given, with the source line of each call.
Usage: call_sites.py ROOT..."""
import pathlib
import re
import sys

NAMES = ("flb_custom_new", "flb_filter_new", "flb_input_new", "flb_output_new")
CALL = re.compile(r"\b(" + "|".join(NAMES) + r")\s*\(")
DEFINITION = re.compile(r"^struct flb_(custom|filter|input|output)_instance \*flb_\w+_new\(")

for argument in sys.argv[1:]:
    root = pathlib.Path(argument)
    print(f"== {argument}")
    files = {}
    calls = {}
    for path in sorted(list((root / "src").rglob("*.c")) + list((root / "plugins").rglob("*.c"))):
        for number, line in enumerate(path.read_text(errors="replace").splitlines(), 1):
            if DEFINITION.match(line):
                print(f"definition {path.relative_to(root)}:{number}")
                continue
            for match in CALL.finditer(line):
                name = match.group(1)
                files.setdefault(name, set()).add(str(path.relative_to(root)))
                calls[name] = calls.get(name, 0) + 1
                print(f"call {name} {path.relative_to(root)}:{number}: {line.strip()}")
    for name in sorted(files):
        print(f"total {name}: calls {calls[name]}, files {len(files[name])}")
