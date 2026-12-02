#!/usr/bin/env python3
"""rows.py BASE.json TIP.json -- K2-BUILTIN-BIT-COUNTS remainder (after K2-CALLER-NONZERO-PRECONDITION and K2-BUILTIN-BIT-COUNTS): the status, leaves
and contract dependencies of every row that spells a bit-count builtin in the
opt-in current reports (snappy.c and lz4.c), and of their callers."""
import json
import sys

ROWS = ("log2_floor", "find_lsb_set_non_zero", "find_lsb_set_non_zero64",
        "LZ4_NbCommonBytes", "compress_fragment",
        "find_match_length", "LZ4_count", "LZ4HC_countPattern")


def read(path):
    out = {}
    for unit in json.load(open(path))["units"]:
        for function in unit.get("functions", []):
            if function["function"] in ROWS:
                out[f"{unit['file']}::{function['function']}"] = {
                    "status": function["status"],
                    "leaves": sorted(f"{d.get('line')}: {d.get('description') or d.get('kind')}"
                                     for d in function.get("diagnostics", [])),
                    "contract_dependencies": function.get("contract_dependencies"),
                    "rule_obligations": function.get("rule_obligations"),
                }
    return out


base, tip = read(sys.argv[1]), read(sys.argv[2])
json.dump({key: {"base": base.get(key), "tip": tip.get(key)}
           for key in sorted(set(base) | set(tip))}, sys.stdout, indent=1)
print()
