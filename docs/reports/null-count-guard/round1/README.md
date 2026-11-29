# NULL-COUNT-GUARD, round 1 (as OTEL-PROTO-NULL-CONDITIONAL-READING)

USER DECISIONS: 2026-11-27 "Phase it, accept 7" (phases B2+B3 of
OTEL-PROTO-PHASE-B as one analyzer card); 2026-11-29, launch this card.
Base `1c948fa14` (integrate/r91). Commits: probe `9faac49ff`,
[prediction](PREDICTION.md) `67bb54238`, semantic `45fc08036` (the measured
tip), `2f2d83c58` (a test-only LLP64 prelude fix).

## Headline

* **Gateway rule 105 (new): count guards.** The null walk keeps count facts
  on unsigned locals and formals whose address is never taken, and the guard
  `n == 0 || p != NULL` a join keeps when every joined state entails it
  (`if (n > 0 && p == NULL) return;`). A positive count (`n > 0`, `n != 0`,
  `n`, or `e < n` compared unsigned, as at a loop head) makes a guarded,
  possibly-null tracked pointer non-null. A write forgets the variable's
  facts. This is the "index below its count" part of the card's path state;
  it needs no protocol fact. `QCore.NullCountGuard`.
* **Moved** (base vs tip, every route that runs here): null `Unknown -> Safe`
  for `ctr_span_set_links` and `span_set_events` (predicted) and
  `convert_otel_attrs` (unpredicted, the same shape), all in
  `ctr_decode_opentelemetry.c`; custody and combined unchanged on every
  route; no `Safe -> non-Safe`, no new `Unsafe`. The system route does not
  move.
* **Not implemented, handed back: the well-formed mark, the unpack-result
  clause and `quant wellformed`.** Of the other 15 predicted rows, two
  (`decode_numerical_data_point_list`, `decode_exponential_histogram_data_point_list`)
  now need only an element identity the walk lacks (registered,
  NULL-TESTED-ELEMENT-IDENTITY). The other 13 read an array or sub-message
  of a message from memory, and in every one read here except
  `clone_variant` a call lies between the point the fact could be stated
  (the unpack, the formal's entry) and the read, if only across a loop's
  back edge. Whether a protobuf-c message
  fact survives a call is a semantic decision fail-closed does not settle
  usefully: forgetting it at every call (the walk's rule for memory facts)
  is sound but moves at most `clone_variant`; keeping it needs either a
  checked non-modification analysis with a named premise or an unchecked
  immutability premise. Options in section 4.

## 1. Probe

**Fixtures** (`conditional_reading_probe` in
`crates/qcore-c-gateway/tests/fluent_otel_proto_contracts.rs`, base pins at
`9faac49ff`): protobuf-c shaped messages (a repeated field `n_spans`/`spans`
and a second count `n_links`, a singular sub-message, a oneof `value_case`
with member `kvlist_value`) unpacked by the shipped
`..._export_trace_service_request__unpack`. At base, every protocol-shaped
read is a candidate: an element below its tested count (`m->spans`,
`m->spans[i]`), a member under its tested case (`v->.kvlist_value`; Clang's
anonymous union renders as `->.`), and the near misses (an encoder-built
`calloc` message, a write to the count between the test and the read, a loop
body calling before the read, an index bounded by another count, a case
tested against the wrong number). The guarded array formal shape
(`GUARDED`) was a candidate at base and is proved at the tip; the other
probe pins are unchanged at the tip (none of them is a count guard).

**Rows** ([evidence/base-pins.json](evidence/base-pins.json)): opt-in
`current --monkey-linked` with the null property on, over the five OTLP
codec units only (`--selection` [scripts/otel-selection.json](../scripts/otel-selection.json);
the 29 linked Monkey units ride along), Fluent Bit 046accf6. All 17
predicted rows (OTEL-PROTO-AUDIT's 17 null rows; its combined row,
`request_data_point_count`, is one of them, custody `Safe`) are null
`Unknown` at base. Their open checks:

| Rows | Open checks at base | What reads them |
|---|---|---|
| `ctr_span_set_links`, `span_set_events` | the array formal (`links`, `events`) below `i < n` after `if (n > 0 && p == NULL) return -1;` | rule 105 (no protocol fact) |
| `clone_variant` | `source->.array_value` under `value_case == ARRAY_VALUE` (no call between) | the well-formed mark and a case fact |
| `clone_array`, `clone_kvlist` | `source` (the inference fails: the loop tests `result == SUCCESS` first) and `source->values` | the mark, a bound, a fact across the loop body's call |
| `decode_service_request`, `decode_scope_metrics_entry`, `decode_resource_metadata_and_attributes`, `decode_scope_metadata_and_attributes` | the member array (`service_request->resource_metrics`, ...) below `index < x->n_y` | the mark across the loop body's call |
| `decode_numerical_data_point_list`, `decode_exponential_histogram_data_point_list` | the array formal under its guard (`data_point_count > 0 && data_point_list == NULL` returns) below `index < data_point_count`, and the element `data_point_list[index]`, tested `== NULL` and then handed to the callee's inferred clause | rule 105 (the formal, discharged at the tip) and an element identity (NULL-TESTED-ELEMENT-IDENTITY) |
| `clone_exemplars_to_kvlist` | the elements `exemplars[index]` read through `->` after `cfl_kvlist_create()` and other calls | element marks across calls (an array formal's elements are memory) |
| `decode_metrics_entry`, `metric_view_create` | oneof members (`metric->.sum`, `source->.gauge`, ...) and sub-messages, after calls | case facts on memory across calls |
| `cmt_encode_opentelemetry_split_payload`, `metrics_batch_view_destroy`, `request_data_point_count` | nested member arrays and their elements (`request->resource_metrics`, `resource->scope_metrics`, `scope->metrics`) | the mark through elements, across calls; `metrics_batch_view_destroy` reads a batch built by the encoder (no unpack reaches it) |

**Corpus route**: not runnable here (no `build/cycle19` inputs); the opt-in
current route holds both codecs' units, so it stands in.

## 2. Rule 105

[Rule text](../../../agents/rules/105.md). Module
`crates/qcore-c-gateway/src/null_deref/count_guard.rs`; hook points in
`null_deref/walk.rs`: `State` gains `counts` (joined in `State::join`,
cleared in `widen_all`), `Walker` gains the count set (computed in `walk`
from the formals and declared locals), `condition` states a count
comparison's arm facts, `store` and the declaration statement forget the
written variable's facts. `null_deref.rs` declares the module.

Soundness: a count and a guarded pointer are never address-taken, so no
call or store through memory writes them; a guard is kept by a join only
when each side entails it; its proofs are the pointer's own non-null proofs
(a moved question stays moved), plus the positive test's line. An unsigned
`e < n` gives `n > 0`; a signed one, `e <= n`, a count read from memory and
any other comparison state nothing. The derived non-null is a fact of the
pointer itself, so a later write to the count does not undo it (the fixture
`in_loop`); a write to the pointer forgets the guard.

**Lean** `QCore.NullCountGuard` ([proof/QCore/NullCountGuard.lean](../../../../proof/QCore/NullCountGuard.lean),
[audit](../../../../proof/AuditNullCountGuard.lean)): `entails_sound`,
`join_sound_left`, `join_sound_right`, `derive_sound`, `forget_sound`,
`unsigned_bound_positive`, `signed_bound_not_positive`,
`at_most_not_positive`, and `vectors_hold` binding the seven `rule_105_*`
fixture shapes. Axioms: `propext`, `Quot.sound` only. A new module rather
than additions to `QCore.NullDeref` (the brief's name): it states only this
rule's facts and keeps the shared module free of a merge hook.

**Fixtures** (`rule_105_*`): proved — the `&&` guard below a loop bound with
a call in the body, the nested `if (n) { if (!p) return; }`, a direct
`if (n)`, a count written after the bound; candidates — the count written
before the bound, the pointer written, a signed count, an address-taken
count, `i <= n`, a guard on another count, no guard.

## 3. Measurement

Each side ran from its own archive tree (`private/onc/side-{base,tip}`) and
its own release `quirin-audit` (base `95f0d1fcd6ec09c2…`, tip
`626aed531c37bd31…`), through `scripts/gate_slot.py audit`
([scripts/run.sh](../scripts/run.sh), [opt-in-current.sh](../scripts/opt-in-current.sh)
with the null property on, [system.sh](../scripts/system.sh)), over
`private/fb-046accf6`. Moved rows and totals: [evidence/moved-rows.json](evidence/moved-rows.json)
([scripts/moves.py](../scripts/moves.py), [scripts/null_rows.py](../scripts/null_rows.py));
predicted rows at the tip: [evidence/tip-pins.json](evidence/tip-pins.json).

| route | side | started / finished (UTC) | exit | custody S/P/U/Unsafe | null S/U/Unsafe | combined S/U/Unsafe |
|---|---|---|---:|---|---|---|
| otel (5 OTLP units + linked Monkey) | base | 23:53:55 / 00:01:18 | 0 | 163 / 1 / 450 / 2 | 299 / 321 / 9 | 126 / 492 / 11 |
| otel | tip | 01:39:53 / 01:45:37 | 0 | 163 / 1 / 450 / 2 | **302 / 318** / 9 | 126 / 492 / 11 |
| opt-in current (whole) | base | 01:46:30 / 02:56:40 | 0 | 1,223 / 2 / 3,572 / 7 | 2,543 / 2,343 / 12 | 1,025 / 3,854 / 19 |
| opt-in current | tip | 01:55:36 / 03:06:03 | 0 | 1,223 / 2 / 3,572 / 7 | **2,546 / 2,340** / 12 | 1,025 / 3,854 / 19 |
| fluent-bit-system | base | 01:33:48 / 01:43:55 | 0 | 124 / 0 / 320 / 4 | 211 / 243 / 0 | 80 / 370 / 4 |
| fluent-bit-system | tip | 01:45:37 / 01:53:41 | 0 | 124 / 0 / 320 / 4 | 211 / 243 / 0 | 80 / 370 / 4 |

(The null file's own custody column counts rows without a custody pair as
`null`; the custody figures above are the custody report's.) Custody rows
and leaves: `changed_rows.py` finds no difference on any route.

**Moved rows (null property; the same three on the otel and opt-in routes):**

| row | base open check | tip proof | justification |
|---|---|---|---|
| `ctr_decode_opentelemetry.c#ctr_span_set_links` | `links` (formal) at `links[index_link]`, :578 | `tested:9530` (the guard `n_links > 0 && links == NULL` returns), `tested:9533` (`index_link < n_links`, compared as `unsigned long`) | predicted; `n_links` is a `size_t` formal and `links` a tracked formal, neither address-taken nor written in the body |
| `ctr_decode_opentelemetry.c#span_set_events` | `events` at `events[index_event]`, :498 | the guard at :493 and `index_event < n_events` | predicted; the same shape |
| `ctr_decode_opentelemetry.c#convert_otel_attrs` | `otel_attr` at `otel_attr[index_kv]`, :436 | `tested:9418` (`n_attributes > 0 && otel_attr == NULL` returns, :429), `tested:9423` (`index_kv < n_attributes && result == 0`, :435) | **unpredicted**: the same shape in a function OTEL-PROTO-AUDIT did not list (its row's only open check); the prediction enumerated only the audit's 17 rows |

Each of the three rows' custody stays `Unknown`, so the combined verdict
does not move.

**Open checks discharged without a verdict move** (rows stay `Unknown`):
the array formal under its guard in `decode_numerical_data_point_list`,
`decode_exponential_histogram_data_point_list`, `decode_histogram_data_point_list`,
`decode_summary_data_point_list` (cmetrics, `data_point_list` below
`index < data_point_count`); `cmt_decode_prometheus_remote_write.c#decode_histogram_time_series`
(`ts`, now moved to its dominating dereference); librdkafka's
`rd_kafka_assignment_serve_pending` (`partitions_to_query` under its
`rd_bool_t` flag `can_query_offsets`, the result of a declared non-null
constructor kept in the proof) and `rd_kafka_q_serve0` (`rk` under the
`rd_bool_t` flag `can_q_contain_fetched_msgs`, moved to the dereference at
check 15). `rd_bool_t` is `uint8_t`, so a flag tested non-zero is a positive
count. What still holds the four cmetrics list rows: the element
`data_point_list[index]`, tested `== NULL` at :842 and then handed to the
inferred clause of its callee, has no place in the walk (an element read is
memory with no path key), so the test does not reach the call; registered as
NULL-TESTED-ELEMENT-IDENTITY.

**Against the prediction.** As predicted on every route but one row:
`convert_otel_attrs` moved too, by the same rule on the same shape. No
other row moved. The other 15 predicted rows did not move, as predicted.

**Pinned routes** (`quirin-audit measure --declared`): not runnable on this
host (no `build/cycle19` inputs or baselines); nothing is reported for them.
On corpus and twelve-home the integrator should expect
`ctraces::ctr_decode_opentelemetry.c::convert_otel_attrs` null
`Unknown -> Safe` beside the two declared moves, reported as unpredicted.

## 4. The decision handed back

The rest of the card (a well-formed mark from a new unpack-result clause,
carried through sub-message, element and selected-member reads, and an
inferred `quant wellformed` precondition) needs two decisions fail-closed
does not settle.

**(a) Does a message fact survive a call?** In the 13 rows that need a
protocol fact, every one read here except `clone_variant` has a call
between the point the fact can be stated and the read (not read in detail:
`cmt_encode_opentelemetry_split_payload` and
`decode_scope_metadata_and_attributes`, whose loops have the same shape;
`metrics_batch_view_destroy` reads an encoder-built batch no unpack
reaches, so it moves under no option): the
loop body's callee (`decode_resource_metrics_entry(ctx, r->resource_metrics[i])`)
runs before the next iteration's read, and `clone_exemplars_to_kvlist`
calls `cfl_kvlist_create()` before its first element read. The walk today
forgets every memory fact at a call (rule 14k), and a callee could, in C,
write any message it can reach.

1. **Forget at every call** (the walk's memory rule). Sound, needs no
   premise, and still needs the whole clause, grammar, frontend and Lean
   work; it moves at most `clone_variant`.
2. **Checked non-modification.** A mark survives a call only when the call
   provably cannot write the message tree: every pointer into it that the
   callee receives goes to an in-unit callee whose summary shows it writes
   nothing through that formal and lets it escape nowhere (a new write and
   escape summary, transitively), and no marked pointer is stored to
   memory; `__free_unpacked` kills the mark. External callees receive string
   and bytes pointers of the message (`cfl_variant_create_from_string(source->string_value)`):
   either they kill the mark (fail-closed; then `clone_array_entry` and
   its callers do not move), or a named premise admits them (a char write
   into a string's own allocation cannot change a message's pointer or
   count fields).
3. **An immutability premise.** "A message protobuf-c unpacked is not
   written between its unpack and its free except by protobuf-c", named in
   every row's assumptions, checked only against the analysed unit's direct
   stores to marked paths (as rule 14y premises whole-object writes). The
   largest yield (up to 12 of the 13 rows), the weakest evidence.

**(b) Where the field facts come from.** Which members are a repeated
field's `n_F`/`F` pair, which are a oneof's members and their case numbers.

* **S1, the consumer's own AST:** protoc-c's header shapes (`size_t n_F`
  immediately before `F`; `F_case` before an anonymous union, each member's
  case constant spelled `<NOT_SET prefix><UPPER(member)>`), refusing every
  mismatch. No new contract data, but it reads naming conventions.
* **S2, the provider:** `generate.py` emits a per-message schema table from
  the pinned descriptors (already read for `--check`), shipped with the
  crate and pinned in `contracts.lock`; the unpack-result clause names only
  "well-formed".

**Recommendation: (a) option 2 with the string/bytes premise refused at
first (external callees given any message pointer kill the mark), and (b)
S2.** It keeps every admitted fact checked by the analysis or pinned by the
provider, and the premise can be admitted later as a separate decision.

## 5. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 1c948fa14
--out <worktree>/private/gate`, started at head `2f2d83c58` (the code of the
final tip; the later commits change only this report, its evidence and the
report index), logs and `gate.json` in the worktree's `private/gate/`:

| step | exit | counts |
|---|---:|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (`--all-targets -D warnings`) | 0 | |
| rust suite (24 packages) | 0 | 728 units, 10,532 passed, 0 failed, 24 ignored |
| reevaluation probe / follow-up | 0 / 0 | |
| Lean audits | 0 | 548 audits, `AuditNullCountGuard` among them |
| Python suite | **1** | 834 tests, 1 failure |

The one Python failure is the base's:
`test_build_matrix_sections.CommittedMatrixIsSelfConsistent.test_each_derived_dimension_matches_the_section_it_counts`
(`dimensions.named_followups` is 1155 against 1154 entries). This card
does not touch `docs/reviews/r0_3/acceptance_matrix.json`, last written by
the base commit `1c948fa14` itself, so the base fails it too; not fixed
here (the matrix generator `docs/reports/remaining-d02/build_matrix.py`
owns the count).

Also run: the LLP64 fixture scan over the changed test file (exit 0, 0
counted; the B1 prelude's plain `size_t` typedef, counted once the file was
touched, now takes `host_abi::size_t_declaration!()`, commit `2f2d83c58`),
`scripts/check_report_hygiene.py` (passed), `scripts/build_docs_index.py`
(the index rewritten), `scripts/apply_amendments.py
integration-amendments.json --check --profiles-base 1c948fa14` (exit 0).
No provider file changed, so the provider gate did not run.

## 6. Ledger, hook points and follow-ups

[integration-amendments.json](../integration-amendments.json) amends
OTEL-PROTO-NULL-CONDITIONAL-READING (rule 105 implemented; the well-formed
mark, clause and inferred precondition wait on section 4) and registers
NULL-TESTED-ELEMENT-IDENTITY (section 3).
No staleness found: at the base `walk.rs` had no index or case fact and no
contract stated an OTP term.

Files likely to conflict: `crates/qcore-c-gateway/src/null_deref/walk.rs`
(the hook points in section 2), `crates/qcore-c-gateway/src/null_deref.rs`
(one `mod` line), generated `docs/agents/gateway.md`,
`docs/agents/README.md`, `proof/QCore.lean` (rerun the generators).
No provider file changed (provider gate not run, no lock diff).
