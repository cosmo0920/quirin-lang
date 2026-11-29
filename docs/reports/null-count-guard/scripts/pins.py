#!/usr/bin/env python3
"""pins.py RUN_DIR BINARY_SHA256_FILE REVISION OUT.json -- card
OTEL-PROTO-NULL-CONDITIONAL-READING: the predicted rows of one `otel` run
(null_rows.py --rows output in RUN_DIR/rows.jsonl), with the run's totals and
digests, as a compact JSON pin."""
import hashlib
import json
import sys


def main() -> int:
    run, binary, revision, out = sys.argv[1:5]
    lines = open(f"{run}/rows.jsonl").readlines()
    rows = [json.loads(line) for line in lines[1:]]
    predicted = [r for r in rows if r["predicted"]]
    document = {
        "schema": "otel-null-conditional-pins/1",
        "revision": revision,
        "route": "opt-in current --monkey-linked --selection scripts/otel-selection.json, "
                 "QCORE_NULL_PROPERTY on, Fluent Bit 046accf6 (private/fb-046accf6)",
        "binary_sha256": open(binary).read().split()[0],
        "null_jsonl_sha256": hashlib.sha256(open(f"{run}/null.jsonl", "rb").read()).hexdigest(),
        "totals": json.loads(lines[0]),
        "predicted_rows": len(predicted),
        "rows": [{k: r[k] for k in ("file", "function", "occurrence", "custody", "null",
                                    "combined", "open")} for r in predicted],
    }
    with open(out, "w") as handle:
        json.dump(document, handle, indent=1)
        handle.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
