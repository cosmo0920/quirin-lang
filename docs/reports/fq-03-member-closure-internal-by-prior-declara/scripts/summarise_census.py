#!/usr/bin/env python3
"""summarise_census.py CENSUS.json... -- card
MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION: one compact JSON document per
census (census.py output): units read, units Clang refused, units with a
newly internal definition, and per name the number of units and of units
where it is a designator or has a function / `void *` pointer parameter."""
import collections
import json
import os
import sys

out = {}
for path in sys.argv[1:]:
    data = json.load(open(path))
    units = collections.Counter()
    designator = collections.Counter()
    pointer_parameter = collections.Counter()
    for row in data["newly_internal"]:
        for name, facts in row["names"].items():
            units[name] += 1
            designator[name] += facts["address_taken"]
            pointer_parameter[name] += facts["function_or_void_pointer_parameter"]
    out[os.path.basename(path)] = {
        "compile_database": data["compile_database"].split("private/")[-1],
        "units": data["units"],
        "clang_failed": [p.split("private/")[-1] for p in data["clang_failed"]],
        "units_with_a_newly_internal_definition": len(data["newly_internal"]),
        "units_with_a_definition_no_longer_internal": len(data["no_longer_internal"]),
        "unit_name_pairs": sum(units.values()),
        "names": {
            name: {"units": units[name], "designator_units": designator[name],
                   "pointer_parameter_units": pointer_parameter[name]}
            for name in sorted(units)
        },
    }
print(json.dumps(out, indent=1, sort_keys=True))
