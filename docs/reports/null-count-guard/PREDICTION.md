# NULL-COUNT-GUARD: prediction (round 2)

Committed before the rework commit. Base `6940d59db` (main, with rule 93,
OTEL-PROTO-NULL-CONDITIONAL-READING). USER DECISION 2026-11-29: "rework
rule 105 as a narrow general count guard on top of rule 93. Don't drop."
Round 1 (base `1c948fa14`, before rule 93) is recorded in
[round1/](round1/README.md).

## What was known when this was written

* **Rule 93 on main** reads protobuf-c messages through a well-formed mark;
  its probe moved the OTLP rows rule 105 moved in round 1
  (`ctr_span_set_links`, `span_set_events`, `convert_otel_attrs`: `T **`
  array formals paired with their count, inferred
  `quant wellformed #B[#N]`), and its path facts are recorded only in a walk
  that can hold a mark.
* **Probe at the merge** (`7aca35429`, `rule_93_overlap` in
  `crates/qcore-c-gateway/tests/fluent_otel_proto_contracts.rs`): a guarded
  array formal rule 93 marks is proved by rule 105's refinement at the test
  (proofs `tested:10`, `tested:11` only), before rule 93's reading: the same
  fact by two routes. An array the caller built carries no mark; only rule
  105 reads it.
* **Round 1's measurement** (opt-in current, base `1c948fa14`): beyond the
  three OTLP rows, rule 105 discharged open checks only in rows that kept
  other open checks (`decode_histogram_time_series`,
  `rd_kafka_assignment_serve_pending`, `rd_kafka_q_serve0` under their
  `rd_bool_t` flags; the four cmetrics `*_data_point_list` formals).
* Not known: the base `6940d59db` runs (running).

## Planned change

Rule 105 defers to rule 93: it never states or derives a non-null on a
pointer that carries a well-formed mark (an entry mark, a `wellformed_result`
value or a reading of one); everything else is unchanged (unsigned
never-address-taken counts, the join-kept guard, writes forget, labels and
asm forget all, signed comparisons and `<=` state nothing). The count
comparison runs after the condition's own reading (rule 93's included).
Lean: `QCore.NullCountGuard` gains the disjointness of the two rules'
proved pointers.

## Predicted movements (base `6940d59db` vs tip, each on its own tree and binary)

* **opt-in current (null on), the OTLP-unit selection, fluent-bit-system:**
  no verdict move expected. On the OTLP rows rule 93 holds the facts and
  rule 105 defers; elsewhere the rows rule 105 touched in round 1 keep other
  open checks. Open checks discharged without a verdict move are expected in
  those rows (each listed in the report). Any `Unknown -> Safe` that does
  occur is a row whose only open checks are unmarked guarded pointers and is
  listed and justified.
* Custody unchanged on every route; no `Safe -> non-Safe`, no new `Unsafe`.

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

**Pinned routes** (`quirin-audit measure --declared`) cannot run on this host
(no `build/cycle19` inputs or baselines).
