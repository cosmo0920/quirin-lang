# OTEL-PROTO-NULL-CONDITIONAL-READING: prediction

Frozen before the analyzer change is written (USER DECISIONS 2026-11-27 "New
provider crate", "Phase it, accept 7"; 2026-11-28 "Land with record" and
"launch B2+B3"). Base: origin/main `c0380068a`. The forecast reads the round
41-42 merged-tree measurement (`private/measure/r41-r42-merged-20261127T235952Z/sides/tip/`,
tip `1a289aa10`, whose analyzer and contracts equal the base's for the five
OpenTelemetry units) and the pinned Fluent Bit tree `66910c10` (corpus and
twelve-home give identical rows for every OpenTelemetry function).

## Mechanism and what it can move

Three additions to the null property (`c.null.deref.v1`) only; custody,
bounds and every other property read none of them.

1. **A well-formed mark.** A new null-only bounds clause
   `ensures normal wellformed_result();` on the four
   `opentelemetry__proto__collector__*__export_*_service_request__unpack`
   declarations (a new module of `quirin-provider-fluent-otel-proto`, pinned):
   the result is NULL or a message protobuf-c unpacked. The mark is carried
   through a singular sub-message read, an element read below a tested count
   and a oneof member read under a tested case of a marked message; no other
   value has it (encoders build the same C types with NULL slots).
2. **Conditional path facts**, consulted only through a mark: `index < count`
   (an unsigned index, or a signed one the comparison converts), `case == N`
   (an `if` test or a `switch` label on a `*_case` discriminant), `count > 0`
   and presence (a tested non-NULL sub-message). A marked message's element
   below its count, its array under a positive count, its selected oneof
   message member and its tested-present sub-message are non-NULL. A fact is
   forgotten at a write to its index, count, case or base variable, at a loop
   head unless both the entry and the back edge carry it, and at every call
   and store unless its place lies inside a marked message (the listed
   premise: no write reaches an unpacked message before its release; a store
   the body makes into a protocol message record forgets every mark and fact).
3. **`quant wellformed #B;` / `quant wellformed #B[#N];`** on an
   OpenTelemetry-message formal (`B` a message pointer, or an element array
   with its count formal `N`), declared or inferred. Inferred when the body's
   walk used the formal's mark for a proof or a discharge, and kept only when
   every in-unit call site discharges it (the actual carries the mark, the
   count actual is the mark's count) and the function's address is not taken;
   an undischarged site removes the callee's reliance, so its checks stay as
   today (Unknown). Cross-unit callers of an external definition's kept clause
   gain a candidate check in the run's fold (marks do not travel).

A row moves only when every candidate it has today is one of these readings
and the precondition chain from an unpack result reaches it. The encoders
(`cmt_encode_opentelemetry.c`, `ctr_encode_opentelemetry.c`) call no unpack:
every call chain there starts from a message the encoder built, so every
tentative clause is removed and no encoder row changes.

## Predicted null-property moves (corpus and twelve-home)

All `Unknown -> Safe` on the null row; custody is unchanged.

| Unit | Function | Candidates today | Resolved by | Callers (fate) |
|---|---|---|---|---|
| `cmt_decode_opentelemetry.c` | `clone_exemplars_to_kvlist` | 15: `exemplars[index]`, `exemplars[index]->filtered_attributes` | `quant wellformed #exemplars[#exemplar_count]`; elements below `exemplar_count`, the filtered-attributes array below its tested count | `decode_numerical_data_point`, `decode_histogram_data_point`, `decode_exponential_histogram_data_point` (stay Unknown: formal `map`, `map->parent`, `bucket_counts`) |
| | `clone_variant` | `source->array_value` (selected member) | `quant wellformed #source`; case `ARRAY_VALUE` tested | `clone_array_entry`, `clone_kvlist_entry` (already Safe; stay Safe, scope now conditional) |
| | `decode_exponential_histogram_data_point_list` | `data_point_list`, `data_point_list[index]` | `quant wellformed #data_point_list[#data_point_count]` | `decode_exponential_histogram_entry` (stays Unknown: `exp_histogram->map`) |
| | `decode_numerical_data_point_list` | the same two | `quant wellformed #data_point_list[#data_point_count]` | `decode_counter_entry`, `decode_gauge_entry` (stay Unknown: `counter->map`, `gauge->map`) |
| | `decode_metrics_entry` | 5 oneof members (`metric->sum`, ...), 5 `metric->metadata` arrays | `quant wellformed #metric`; `data_case` tested; `index < metric->n_metadata` | `decode_scope_metrics_entry` (moves) |
| | `decode_resource_metadata_and_attributes` | `resource->attributes` | `quant wellformed #resource`; `index < resource->n_attributes` | `decode_resource_metrics_entry` (stays Unknown: formal `context_list` at :2033) |
| | `decode_scope_metadata_and_attributes` | `scope->attributes` | `quant wellformed #scope` | `decode_scope_metrics_entry` (moves) |
| | `decode_scope_metrics_entry` | `metrics->metrics` | `quant wellformed #metrics` | `decode_resource_metrics_entry` (stays Unknown) |
| | `decode_service_request` | `service_request->resource_metrics` | `quant wellformed #service_request` | `cmt_decode_opentelemetry_create` (stays Unknown: formal `result_context_list` at :2122; it passes the unpack result, which discharges) |
| `cmt_encode_opentelemetry_batch.c` | `cmt_encode_opentelemetry_split_payload` | 5: the three arrays and the `resource`, `scope` elements | the unpack result's mark (no precondition) | external; no new precondition, so no caller in another unit changes |
| | `request_data_point_count` | 3 arrays | `quant wellformed #request` | `cmt_encode_opentelemetry_split_payload` (moves) |
| `ctr_decode_opentelemetry.c` | `ctr_span_set_links` | `links`, `links[index_link]` | `quant wellformed #links[#n_links]` (signed index converted by the comparison) | `ctr_decode_opentelemetry_create` (stays Unknown: formal `out_ctr`, cross-unit `ctr_create` results); external, no caller in another analysed unit |
| | `span_set_events` | `events`, `events[index_event]` | `quant wellformed #events[#n_events]` | `ctr_decode_opentelemetry_create` (stays Unknown) |

13 null rows. **Combined:** `cmt_encode_opentelemetry_batch.c::request_data_point_count`
`Unknown -> Safe` (custody already Safe); no other moved row has a Safe
custody row, so no other combined row moves.

**The other four of the audit's seventeen stay Unknown:**
`clone_array` and `clone_kvlist` (the formal `source` is dereferenced inside
`result == SUCCESS && index < source->n_values`, so a path the walk cannot
decide skips the dereference and no `quant null-deref` is inferred; their
element candidates resolve), `metric_view_create` (formal `source`; its
`*metric = *source` stores into a protocol record, which forgets every mark)
and `metrics_batch_view_destroy` (its arrays are the encoder's own views: no
mark).

**Rows whose precondition changes without a verdict move** (scope text only):
the cmetrics decoder's `clone_array_entry`, `clone_kvlist_entry` and the
ctraces decoder's `convert_any_value` are Safe today with an unconditional
scope and become Safe conditional on `quant wellformed #source` /
`#val`; the Unknown rows `clone_array`, `clone_kvlist`,
`decode_data_point_labels`, the three `decode_*_data_point` rows,
the four `decode_*_entry` rows, `decode_histogram_data_point_list`,
`decode_summary_data_point_list`, `decode_resource_metrics_entry`,
`convert_otel_attrs`, `convert_array_value`, `convert_kvlist_value`,
`span_set_attributes`, `resource_set_data`, `ctr_scope_span_set_scope` and the
batch file's `batch_add_metric`, `batch_ensure_resource`,
`batch_ensure_scope` gain clauses and stay at their verdicts. Null tallies on
corpus and on twelve-home: Safe +13 (conditional +15, unconditional -2:
`split_payload` +1, the three rescoped rows -3), Unknown -13; combined Safe
+1, Unknown -1. No `Safe -> non-Safe` move, no new `Unsafe`; the two
provisional custody `Unsafe` rows (`set_spans`, `set_scope_spans`) are custody
rows and do not move.

## Custody (the measure's comparison)

The `measure-prediction` block compares custody rows. The change reads only
null-only clauses (removed from the bounds consumer's view and its digest) and
changes no custody input, so no custody row moves on any route. The null moves
above are checked by the integrator against the routes' `*-null.jsonl`
(evaluation profile `null_verdicts`).

```measure-prediction
route corpus
none
route twelve-home
none
route system
none
route slice
none
```

## Predicted leaf changes (null rows, corpus and twelve-home)

* The candidate checks named in the table become `proved` with a
  `wellformed:*` proof; the moved rows list the premise among their
  assumptions and depend on `wellformed-result:` the unpack they rest on.
* No candidate appears anywhere: an in-unit call site that cannot discharge a
  tentative clause removes it, and no external definition with a kept clause
  has a caller in another analysed unit.
* system and slice analyse no OpenTelemetry unit: byte-identical null rows
  apart from the bounds environment's digest.
