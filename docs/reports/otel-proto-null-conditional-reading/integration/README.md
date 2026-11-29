# OTEL-PROTO-NULL-CONDITIONAL-READING integration (round 43 landing)

The round 43 landing (`integrate/r43`) merged OTEL-PROTO-NULL-CONDITIONAL-READING
(phases B2+B3 of OTEL-PROTO-PHASE-B) onto main after integrate/r89–r90. Its
prediction ([PREDICTION.md](../PREDICTION.md)) was committed before the
implementation and names the callers of every row it moves. The gate record is
[gate.json](gate.json); the raw scope record stays private, named there by its SHA-256.

## Measurement

Measured twice with `quirin-audit measure` over the four live routes. The
second record is the one beside this file
([native-comparison.json.gz](native-comparison.json.gz)).

1. **Declared**, base `rev:c0380068a`, tip `rev:3533c8028` (the card's code tip):
   `--declared ../PREDICTION.md` matched custody on corpus, system and slice.
   Twelve-home was not compared: the measurement slot's 7 GiB memory budget
   killed its base side (exit -9) while the full landing gate shared the host.
   On corpus, the null rows moved exactly as predicted.
2. **Merged tree**, base `rev:431700364` (main after r89–r90), tip
   `rev:2f9bbaa66`: status complete. On corpus and twelve-home exactly the 13
   predicted null rows move Unknown → Safe, plus the predicted combined row;
   custody does not change; system and slice do not change. This run's
   twelve-home route stands in for the declared run's killed one.

| Route | Null before (Safe / Unknown / Unsafe) | Null after | Rows (Safe / Unknown / Unsafe) |
|---|---|---|---|
| corpus | 2,553 / 2,351 / 17 | 2,566 / 2,338 / 17 | 1,201 / 3,619 / 14, unchanged |
| twelve-home | 2,553 / 2,351 / 17 | 2,566 / 2,338 / 17 | 1,201 / 3,619 / 14, unchanged |
| system | 211 / 243 / 0 | unchanged | 124 / 320 / 4, unchanged |
| slice | 190 / 216 / 0 | unchanged | 65 / 4 Pending / 334 / 1, unchanged |

Moved null rows (Unknown → Safe), all predicted:

- `cmetrics::cmt_decode_opentelemetry.c`: `clone_exemplars_to_kvlist`,
  `clone_variant`, `decode_exponential_histogram_data_point_list`,
  `decode_metrics_entry`, `decode_numerical_data_point_list`,
  `decode_resource_metadata_and_attributes`, `decode_scope_metadata_and_attributes`,
  `decode_scope_metrics_entry`, `decode_service_request`.
- `cmetrics::cmt_encode_opentelemetry_batch.c`:
  `cmt_encode_opentelemetry_split_payload`, `request_data_point_count` (its
  combined verdict also moves Unknown → Safe; custody was already Safe).
- `ctraces::ctr_decode_opentelemetry.c`: `ctr_span_set_links`, `span_set_events`.

The four bounded rows the prediction keeps Unknown (`clone_array`,
`clone_kvlist`, `metric_view_create`, `metrics_batch_view_destroy`) stay
Unknown; several rows change only scope (now conditional on an inferred
`quant wellformed` clause). The two provisional Unsafe ctraces rows
(`set_spans`, `set_scope_spans`) do not move.

## Merge

Main moved to `431700364` (r89 OUT-SLOT-MEMBER-THEN-FRESH, r90
K2-BUILTIN-BIT-COUNTS) during the card. The merge conflicted only in generated
files (`docs/agents/README.md`, `docs/agents/gateway.md`,
`docs/reports/README.md`), which were regenerated. Rule id 93 was still free.
Code changed on both sides, so the full landing gate ran on the merged tip.

## Recorded concerns

- The premise that no write reaches an unpacked message before its release is
  listed as an assumption, not checked across callees
  (`OTEL-NULL-UNPACKED-NO-WRITE-PREMISE`).
- An external definition's kept `quant wellformed` clause is not checked at
  indirect callers in other units; the two external definitions that keep one
  have no outside caller (card report).
