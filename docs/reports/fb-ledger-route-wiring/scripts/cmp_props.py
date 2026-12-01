#!/usr/bin/env python3
"""cmp_props.py A B -- FB-LEDGER-ROUTE-WIRING: compare two property outputs
(JSON lines, or one JSON document) of two runs, ignoring only the run-identity
fields of a hypothesis context (`evidence_version`, `assumptions`,
`build_identity`, which name the measured binary's revision). Prints the row
counts and how many rows differ; also compares any JSON object keyed by
`hypothesis_context` nested anywhere."""
import json
import sys

RUN = {"evidence_version", "assumptions", "build_identity"}


def strip(value, key=""):
    if isinstance(value, dict):
        return {
            k: strip(v, k)
            for k, v in value.items()
            if not (key == "hypothesis_context" and k in RUN)
        }
    if isinstance(value, list):
        return [strip(v) for v in value]
    if isinstance(value, str):
        # The side trees' own paths (side-base, side-tip) are run identity.
        return value.replace("/side-base/", "/side/").replace("/side-tip/", "/side/")
    return value


def load(path):
    text = open(path).read()
    try:
        return [strip(json.loads(text))]
    except json.JSONDecodeError:
        return [strip(json.loads(line)) for line in text.splitlines() if line.strip()]


def main() -> int:
    a, b = load(sys.argv[1]), load(sys.argv[2])
    differing = sum(1 for x, y in zip(a, b) if x != y) + abs(len(a) - len(b))
    print(json.dumps({"rows": [len(a), len(b)], "differing": differing}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
