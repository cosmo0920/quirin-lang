#!/usr/bin/env python3
"""null_rows.py NULL.jsonl [--rows] -- card OTEL-PROTO-NULL-CONDITIONAL-READING:
the null property's rows of one `current` run (QCORE_NULL_PROPERTY), keyed by
unit file, function and occurrence. Prints the custody / null / combined
totals, then (with --rows) each row as a JSON line with its verdicts and its
non-discharged checks (kind, line, subject, outcome, sources)."""
import collections
import json
import sys

PREDICTED = {
    "lib/cmetrics/src/cmt_decode_opentelemetry.c": [
        "clone_array", "clone_exemplars_to_kvlist", "clone_kvlist", "clone_variant",
        "decode_exponential_histogram_data_point_list", "decode_metrics_entry",
        "decode_numerical_data_point_list", "decode_resource_metadata_and_attributes",
        "decode_scope_metadata_and_attributes", "decode_scope_metrics_entry",
        "decode_service_request"],
    "lib/cmetrics/src/cmt_encode_opentelemetry_batch.c": [
        "cmt_encode_opentelemetry_split_payload", "metric_view_create",
        "metrics_batch_view_destroy", "request_data_point_count"],
    "lib/ctraces/src/ctr_decode_opentelemetry.c": ["ctr_span_set_links", "span_set_events"],
}


def short(path):
    marker = "fluent-bit-clang-source/"
    return path.split(marker, 1)[1] if marker in path else path


def rows(path):
    out = {}
    seen = collections.Counter()
    for line in open(path):
        line = line.strip()
        if not line:
            continue
        row = json.loads(line)
        if "function" not in row:
            continue
        key = (short(row.get("file", "")), row["function"])
        seen[key] += 1
        null = row.get("null") or {}
        out[key + (seen[key],)] = {
            "custody": row.get("custody"),
            "null": null.get("verdict"),
            "combined": row.get("combined"),
            "open": [
                {k: c.get(k) for k in ("kind", "line", "subject", "outcome", "sources")}
                for c in null.get("checks", [])
                if c.get("outcome") not in ("proved", "moved", "excluded")
            ],
            "reasons": null.get("reasons", []),
            "scope": null.get("scope"),
        }
    return out


def main() -> int:
    data = rows(sys.argv[1])
    totals = {k: collections.Counter(v[k] for v in data.values())
              for k in ("custody", "null", "combined")}
    print(json.dumps({"rows": len(data), **{k: dict(sorted(v.items(), key=str))
                                           for k, v in totals.items()}}))
    if "--rows" in sys.argv:
        for key, value in sorted(data.items()):
            predicted = key[1] in PREDICTED.get(key[0], [])
            print(json.dumps({"file": key[0], "function": key[1], "occurrence": key[2],
                              "predicted": predicted, **value}))
    return 0


if __name__ == "__main__":
    sys.exit(main())
