#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card R131-INSTANCE-CONSTRUCTORS probe: print every source line the four
constructors' module headers cite, at the source root given, so each citation
can be checked by eye. Usage: citations.py ROOT"""
import pathlib
import sys

CITED = {
    "src/flb_output.c": [1221, 1235, 1249, 1275, 1283, 1288, 1313, 1365, 1485, 1488, 1495, 1084],
    "src/flb_processor.c": [772, 786, 788],
    "src/flb_filter.c": [447, 457, 487, 492, 496, 519, 528, 529, 429],
    "src/flb_custom.c": [139, 146, 153, 157, 166, 172, 178, 182, 187, 190, 200, 203, 214, 215, 220, 222],
    "src/flb_input.c": [352, 373, 380, 404, 415, 420, 437, 525, 707, 710, 716, 2219],
}

root = pathlib.Path(sys.argv[1])
for name, numbers in CITED.items():
    lines = (root / name).read_text(errors="replace").splitlines()
    for number in numbers:
        print(f"{name}:{number}: {lines[number - 1].strip()}")
