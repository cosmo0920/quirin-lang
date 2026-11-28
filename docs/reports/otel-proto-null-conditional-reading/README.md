# OTEL-PROTO-NULL-CONDITIONAL-READING

USER DECISIONS 2026-11-27 (verbatim): "New provider crate", "Phase it, accept
7"; 2026-11-28: "Land with record", "launch B2+B3". Phases B2+B3 of
[OTEL-PROTO-AUDIT](../otel-proto-audit/README.md) §6 as one analyzer card
(round 43). Base origin/main `c0380068a`. Prediction:
[PREDICTION.md](PREDICTION.md), committed first (`5ab5fd4aa`). Gateway rule
[93](../../agents/gateway.md#constraint-93).

## 1. What the null property now reads

The null walk refined only NULL tests. Three additions, each in a new
role-named module behind one-line hooks of `null_deref/walk.rs` (a member or
element read, an element access's pointer, a condition, a NULL test's
non-null arm, a store, a memory write, a call, a switch label):

| Item | Where | What |
|---|---|---|
| Path facts | `qcore_core::null_conditional` (decisions), `null_deref/conditional.rs` (keys, hooks) | `index < count` (an unsigned index, or a signed one the comparison converts to the count's unsigned type), `0 < count`, `case == N` (`if` and `switch` labels), presence (a tested non-NULL sub-message). Must-facts: a loop head keeps one only when the entry and the back edges carry it (the existing fixed point, the facts in the state's equality). A write to a variable forgets every fact and array mark naming it; a call or memory store forgets every memory fact outside a marked message; a store into a protocol message record (or through a marked value) forgets every memory fact and every mark. Nothing decides a branch. Recorded only in a walk that can hold a mark, so every other walk is unchanged. |
| Well-formed mark | `null_deref/protocol.rs` (protoc-c 1.5 layouts from the unit's headers), `bounds_contract.rs` (`ensures normal wellformed_result();`) | A result of a callee whose `wellformed_result` is in force (pinned, not held) is marked. A marked message's singular message member is marked (non-NULL under presence), its repeated message member an array marked with its count place `n_F` (non-NULL under a positive count), an element below the count non-NULL and marked, a oneof message member under its tested case non-NULL and marked (its number read from the `PREFIX__O__NOT_SET` constant's family, refused unless exactly one prefix spells the record's tag). An unmarked value reads nothing. |
| `quant wellformed` | `null_deref/wellformed.rs`, `frontend.rs` (`QuantWellformed`), `bounds_contract.rs` (`BoundsClause::Wellformed`) | `quant wellformed #B;` / `quant wellformed #B[#N];`, declared (an entry mark and a caller obligation: candidate when undischarged, held when held) or inferred: an OpenTelemetry-message formal (`T *`, or `T **` paired with the one integer formal bounding or accompanying it) whose mark the walk used, kept only when every in-unit call site discharges it and the function's address is not taken. The unit is re-walked until no clause is removed (at most 64 walks, then none is kept); a recursive edge's callee is checked against the previous walk's clauses. The scope names every kept clause; `DefinitionSummary.wellformed` exports it and the run's fold makes every caller in another unit a candidate (`null_fold.rs`; marks do not travel). |

The premise every mark-resting proof lists: protobuf-c's unpack postcondition
holds of the marked values, and no write reaches an unpacked message before
its release (`conditional::PREMISE`; the analysed body's own stores into a
protocol record are checked, a callee's are not).

## 2. Contracts

`quirin-provider-fluent-otel-proto/contracts/fluent_otel_proto/wellformed.qv`
(the crate's first bounds view): `ensures normal wellformed_result();` on the
four export-request `__unpack` functions, pinned with `quirin-audit pin
--bounds` at `046accf6` (a private shared clone of the Fluent Bit checkout)
and `66910c10` (the cycle19 tree) in `bounds-contracts.lock`;
`providers/contracts.py sync` wrote the load-path record (`bounds_view`) and
the inventory lock (4 declarations, 8 clauses). A crate test pins the module to
exactly `generated.qv`'s unpack prototypes. Grammar
[G05n](../../QCORE_IMPLEMENTED_GRAMMARS_r0_3.md#g05n-well-formed-protocol-messages),
contract specification C09.3 §4. Both clauses are null-only: the bounds
consumer's view and digest drop them, so custody and bounds read nothing new.

## 3. Lean and formulas

`QCore.NullConditional` (`proof/AuditNullConditional.lean`, standard axioms
only): facts in a world, `join_sound`, `writeVariable_sound`,
`writeMemory_sound` (under the no-write premise), `forgetProtocol_sound`;
marks over a `Heap` with the unpack postcondition `WellFormed` closed under
children; `element_reading_sound`, `array_base_sound`,
`singular_reading_sound`, `repeated_reading_sound`, `selected_reading_sound`,
`unmarked_reads_nothing`, `discharged_sound`, `converted_index_nonnegative`;
shared vectors for the member, element and discharge decisions
(`crates/qcore-core/tests/null_conditional.rs` reads them). The 13 conditions
and refusals are formulas of a new NCR block (29 terms, 4 sorts) in
[formulas.json](formulas.json), checked by `guarded_proposition`
(`crates/qcore-frontend/tests/otel_null_conditional_formulas.rs`), one Lean
theorem each (`formula_ncr_*`).

## 4. Fixtures

`crates/qcore-c-gateway/tests/otel_null_conditional_reading.rs`, on the
reproduced protoc-c shapes (sizes `__SIZE_TYPE__`, the case enumeration an
`unsigned int` typedef): an element below the tested count of an unpacked
message is proved, and the same body without `wellformed_result` keeps both
candidates; a write to the index or into the message forgets the fact; a
signed index compared without conversion states nothing, a converted one
does; a oneof member under an `if` or `switch` case and a tested-present
sub-message after a call are proved, the member without its case is not; an
inferred array clause is kept across a call chain (including a body that only
hands the array on) and removed by a caller passing an array it built or a
count that is not the mark's; a declared clause is a candidate at an
unmarked actual; the clause shapes parse and refuse. `null_fold.rs`: a kept
clause is a candidate at a caller in another unit.

## 5. The prediction and what was checked here

[PREDICTION.md](PREDICTION.md): 13 null rows and the combined
`request_data_point_count` row `Unknown -> Safe` on corpus and twelve-home;
custody none on every route (the measure's block); `clone_array_entry`,
`clone_kvlist_entry` and ctraces `convert_any_value` rescoped to conditional.
The live routes cannot be run from this worktree. A **private probe, not a
measurement**: `quirin-audit current --selection` over the five OpenTelemetry
units at `66910c10`, the base snapshot and binary of the round 41-42 merged
tip against this tip's binary
(`private/r43/probe-base/null.jsonl` sha256 `8c17227a…98aa`,
`private/r43/probe-tip2/null.jsonl` `0f818753…e505`). It moved exactly the 13
predicted rows and the combined row, and rescoped exactly the three rows. It
also moved ctraces `convert_otel_attrs`, which on corpus keeps the fold's
cross-unit candidate `ctr_decoded_attributes->.ctr_attr` at
`ctr_attributes_destroy` (`ctr_attributes.c` is not in the probe), so the
prediction leaves it Unknown. The integrator's measurement decides:

```sh
target/release/quirin-audit --plugin-path target/release --output <dir> --timeout-ms 36000000 measure --inputs crates/quirin-audit-plugin-measure/inputs/live.json --inputs-base /media/Data/GitHub/quirin-lang --side base=rev:c0380068a --side tip=rev:<code tip> --declared docs/reports/otel-proto-null-conditional-reading/PREDICTION.md
```

with the null rows compared from each route's `*-null.jsonl`.

## Scoped card gate

`python3 scripts/gate_scope.py --base c0380068a` on code tip `3533c8028`
([gate.json](gate/gate.json); log `private/gate-scope/20261128T150513Z-2940586/`):
submodules, fmt, Clippy, both reevaluation examples, Lean (540 audits, all:
a proof root changed), the Python suite (834 tests), the provider gate
(package build and verify, 188 provider tests, provider fmt and Clippy) exit
0. The Rust suite (whole: core crates reached) ran 731 units, 10,462 passed,
1 failed, 24 ignored: the one failure is the known host test
`qcore-audit::test::libcurl_user_crate_versions::the_libcurl_ranges_follow_the_audited_curlver_header`,
the brief's one tolerated failure, so the runner and the gate exit 101/1.
Two earlier runs on `ed8be987f` and `dd8164890` found the deliberate pin
updates repaired in `dd8164890` and `3533c8028` (the view-relation census,
the tracked bounds-module list, the block-order tests, the rule page).

## 6. Boundaries

* **The four of the audit's seventeen that stay Unknown.** `clone_array`,
  `clone_kvlist`: the formal is dereferenced inside `result == SUCCESS &&
  index < source->n_values`, so a path the walk cannot decide skips it and no
  `quant null-deref` is inferred. `metric_view_create`: formal `source`, and
  `*metric = *source` stores into a protocol record (every mark forgotten).
  `metrics_batch_view_destroy`: the encoder's own views carry no mark.
* **The no-write premise** is listed, not checked across callees or aliases.
* **An external definition's kept clause** is checked at direct callers in
  other analysed units (a candidate each); an indirect caller in another unit
  is not seen, as for rule 14p's inferred `quant null-deref`. The row is
  `Safe` conditional on the clause, which its scope names. The two external
  definitions that keep one (`ctr_span_set_links`,
  `ctr_scope_span_set_scope`) have no caller outside their unit.
* **Not read**: the OTP block's string and bytes facts, `has_` flags of
  proto3 optional scalars, an index that is a memory path. Each is a
  candidate as before.
* **The oneof number** comes from protoc-c's constant names in the unit's
  headers, not from the descriptors (`generate.py` pins the headers' digests).

## 7. Follow-ups ([integration-amendments.json](integration-amendments.json))

Retired: `OTEL-PROTO-NULL-CONDITIONAL-READING`. Amended: `OTEL-PROTO-PHASE-B`
(B2+B3 done), `OTEL-PROTO-PHASE-B1-CALLER-PREDICTION` (the caller part
discharged by PREDICTION.md; the Unsafe-row witness part stays open).
Registered: `OTEL-NULL-SHORT-CIRCUIT-FORMAL`, `OTEL-NULL-UNPACKED-NO-WRITE-PREMISE`,
`OTEL-NULL-STRING-BYTES-FACTS`.
