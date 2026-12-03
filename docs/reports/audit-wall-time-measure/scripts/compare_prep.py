#!/usr/bin/env python3
"""Card AUDIT-WALL-TIME-MEASURE: compare two prepared output directories.

    compare_prep.py LEFT RIGHT [--json OUT]

Walks every regular file of both trees (the clone's .git directory excluded:
its index and logs carry clone times), replaces each tree's own absolute path
in the other's bytes, and sorts files into identical / differing / only-left /
only-right. For the step records it also compares JSON with the build argv's
-jN, prepare.json's argv/build_jobs, and digests of records named there
masked, so a record differs "only in the job count" or does not.
"""

import hashlib
import json
import re
import sys
from pathlib import Path

MASKED_DIGESTS = ("provenance_sha256", "configuration_sha256")


def files(root: Path) -> dict:
    out = {}
    for path in root.rglob("*"):
        rel = path.relative_to(root)
        if rel.parts[:2] == ("fluent-bit-clang-source", ".git"):
            continue
        if path.is_file() and not path.is_symlink():
            out[str(rel)] = path
    return out


def masked(value, key=None):
    if isinstance(value, dict):
        return {k: ("<masked>" if k in ("argv", "build_jobs") + MASKED_DIGESTS else masked(v, k))
                for k, v in value.items()}
    if isinstance(value, list):
        return [masked(v, key) for v in value]
    if isinstance(value, str) and re.fullmatch(r"-j[0-9]+", value):
        return "-j<N>"
    return value


def differences(a, b, path="") -> list:
    """The JSON paths at which two records differ (leaves)."""
    if isinstance(a, dict) and isinstance(b, dict):
        out = []
        for key in sorted(set(a) | set(b)):
            out += differences(a.get(key), b.get(key), f"{path}.{key}")
        return out
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        out = []
        for index, (x, y) in enumerate(zip(a, b)):
            out += differences(x, y, f"{path}[{index}]")
        return out
    return [] if a == b else [path]


def main() -> int:
    args = sys.argv[1:]
    out = None
    if "--json" in args:
        index = args.index("--json")
        out = args[index + 1]
        args = args[:index] + args[index + 2:]
    left, right = Path(args[0]).resolve(), Path(args[1]).resolve()
    lf, rf = files(left), files(right)
    lb, rb = str(left).encode(), str(right).encode()
    result = {"left": str(left), "right": str(right), "identical": 0, "differing": [],
              "only_left": sorted(set(lf) - set(rf)), "only_right": sorted(set(rf) - set(lf)),
              "records_equal_masked": {}, "named": {}}
    for rel in sorted(set(lf) & set(rf)):
        a = lf[rel].read_bytes()
        b = rf[rel].read_bytes().replace(rb, lb)
        if a == b:
            result["identical"] += 1
        else:
            result["differing"].append(rel)
    for rel in ("prepare.json", "fluent-bit-clang-production/build-provenance.json",
                "monkey/qcore-monkey-inputs.json"):
        if rel in lf and rel in rf:
            a = json.loads(lf[rel].read_text())
            b = json.loads(rf[rel].read_bytes().replace(rb, lb).decode())
            result["records_equal_masked"][rel] = masked(a) == masked(b)
            result.setdefault("record_differences", {})[rel] = differences(masked(a), masked(b))
    for rel in ("fluent-bit-clang-production/compile_commands.json",
                "monkey/monkey-build/compile_commands.json",
                "fluent-bit-clang-production/cmetrics-audit.json.config"):
        result["named"][rel] = rel not in result["differing"] and rel in lf and rel in rf
    summary = {k: (len(v) if isinstance(v, list) else v) for k, v in result.items()
               if k not in ("named", "records_equal_masked")}
    print(json.dumps({"summary": summary, "named_identical": result["named"],
                      "records_equal_masked": result["records_equal_masked"]}, indent=2))
    print("differing:")
    for rel in result["differing"]:
        print("  " + rel)
    for side in ("only_left", "only_right"):
        if result[side]:
            print(f"{side}:")
            for rel in result[side]:
                print("  " + rel)
    if out:
        Path(out).write_text(json.dumps(result, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
