# CALL-BOUNDARY-RELATION-DESIGN: specification and gap map

Card CALL-BOUNDARY-RELATION-DESIGN. User decision 2026-12-01: launch the
ATS2-review first-wave cards. Base main `af33ab17f` (r108), with the
review branch `b19d4e728` merged. The card is documentation and a Python
skeleton: no analyser change, no rule (reserved id 131 unused), no Lean.

## What this card adds

- [The call-boundary relation](../../development/call-boundary-relation.md),
  a design doc referenced from the contract specification's C12. It covers
  the review's five parts. For each part it gives the information content,
  the existing mechanism (file, rule), what is missing, and the checker rule
  in fail-closed terms. It covers the review's points on `resource_borrowed`,
  uncovered exits, equal counts, distinct fact classes, and replay or
  carriage at import.
- The acceptance-harness specification (same page, "Acceptance harness")
  and its skeleton comparison script `scripts/call_boundary_acceptance.py`,
  with nine tests in `scripts/tests/test_call_boundary_acceptance.py`. No
  route writes the `call_boundaries` row field yet, so the script reports
  every postcondition and equivalence group `unavailable`, never matched.
- The gap map below, and the follow-ups in `integration-amendments.json`.

The design is a new page under `docs/development/` rather than a section of
the specification. It states no rule: the specification gets a non-normative
pointer, so each later card's rule stays the one authority for its part
([operations](../../agents/operations.md#working-rules)).

## Verification method

Each review claim was checked by reading the code and the tests at
`af33ab17f`, as the review README did at `e578b8b21`. No Rust probe was run,
because the card changes no analyser input. Line drift since the review's
snapshot:

- The loader's refusal of retention beside a disposition is the
  `is_relational ||` condition at `contract_loader.rs:3097`, not `:3051`.
- The CTraces wrapper pin is `context_lifetime.qv:296`, not `:267`; `:267` is
  the comment above it.

## Gap map

States are at `af33ab17f`. "Met" means the criterion holds on main with the
cited pin. "Refused" means main answers `Unknown`, which is the fail-closed
outcome, and a card is needed to do better.

| Review item / acceptance criterion | State at `af33ab17f` | Evidence | Closing card |
|---|---|---|---|
| **Case 1** (CFL/FB SDS). Discarded result keeps its bounded behaviour | Met | Rule 12x as amended by CFL-SDS-PRINTF-SLOT-MOVE-FORMS (r108); `QCore.SlotMoveForms.a_discarded_result_is_the_table` | — |
| Case 1. A bound result has a checked post-slot alias or goes Unknown | Met | `resource_return_slot_pointee` (C04.3.6) on `cfl_sds_printf`, `flb_sds_printf`, `flb_sds_cat_utf8`; every other use refused `slot-pointee-result-undecided` | — |
| Case 1. Releasing the slot invalidates a retained alias | Met | Rule 12y's ending applied to the borrow: `interior-borrow-ended`, refused, never accused | — |
| Case 1. Handing the alias back transfers at most one live duty | Refused (`s = tmp` rebinds the slot to a non-owning name; `UnknownAlias`) | Follow-up SLOT-POINTEE-RESULT-STORED-BACK (113 `tmp = flb_sds_printf` calls in the `046accf6` tree) | SLOT-POINTEE-RESULT-STORED-BACK (queued, r109–r124) |
| Case 1. Status, result nullness and slot ownership kept distinct | Met by declaration: the result owns nothing; on NULL the slot keeps its object | C04.3.6; `sds_lifetime.qv:650-688` | Measured by CALL-BOUNDARY-ACCEPTANCE-HARNESS |
| **Case 2** (`rp_take`). `if (rp_take(p) != 0)` and `int rc; rc = rp_take(p); if (rc != 0)` | Met | `relational_postconditions.rs` `a_tested_transfer_instantiates_each_edge`, `a_stored_return_tested_next_is_the_tested_call` | — |
| Case 2. `int rc = rp_take(p); if (rc != 0)` | Refused `relational-untested` | `relational_postconditions.rs` `the_same_call_without_a_test_is_not_safe` | RELATIONAL-INIT-DECLARATOR (in flight beside this card) |
| Case 2. A guard spanning both classes cannot establish transfer | Met (refused) | `a_test_that_does_not_separate_the_classes_is_refused` (`>= 0`, `&&`) | — |
| Case 2. A reassigned result or a lost correlation cannot establish transfer | Met by construction: rule 11r reads only the statement right before the test. No test pins a reassignment between the store and the test | Rule 11r (2); CG23-DISPOSITION-TEST-POSITIONS | Pinned by CALL-BOUNDARY-ACCEPTANCE-HARNESS controls |
| Case 2. Independent disjoint work must not alter the result generation | Not pinned | — | CALL-BOUNDARY-ACCEPTANCE-HARNESS control |
| Case 2. The three spellings have equivalent per-exit custody and premises | Unmeasurable: no route publishes a per-call account | — | CALL-BOUNDARY-ACCOUNT-RECORD, then the harness's equivalence group |
| **§3 agreement** (L07.4 vs C09.3 on `quant live #B`) | Open: the two specifications disagree | `QCORE_SPEC_r0_3.md` §L07.4, contract spec C09.3, rule 14q | QUANT-LIVE-NULLABLE-OWNER (in flight); QUANT-LIVE-CUSTODY-READING (registered) |
| **Case 3** (CFL → CTraces → span setter). Rule-package obligations through a cross-unit import | Refused: a home row carrying one is not exported | `legacy_cross_unit.rs` (`rule_obligations.is_empty()`) | CROSS-UNIT-OBLIGATION-CARRY (in flight); ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS |
| Case 3. A forwarding wrapper's disposition through the import | Refused/absent: `CrossUnitExport` carries a plain `ResourceFunctionContract` and lifetime effects only; the wrapper reaches other units through a separate pinned declaration (`ctr_attributes_set_array`) | `legacy_cross_unit.rs:54-58`; `context_lifetime.qv:296` | **CROSS-UNIT-DISPOSITION-CARRY** (new) |
| Case 3. Carry the wrapper's actual nonnull requirement; do not widen nullable input | Met: the pin states `nonnull` (the refusing direction), the base `cfl_kvlist_insert_array` states `nullable` | `context_lifetime.qv:262-304`, `sds_lifetime.qv:413` | — |
| Case 3. Withhold on stale home, mismatched link identity, refuted body, missing premise | Met for the plain import | Rules 4c, 10g, 40 | Must hold for the disposition too: CROSS-UNIT-DISPOSITION-CARRY |
| Case 3. Direct, local-wrapper and cross-unit variants compared | Unmeasurable (no per-call account) | — | CALL-BOUNDARY-ACCOUNT-RECORD + harness |
| **Case 4** (cJSON `add_item_to_object`). Retention beside return-dependent transfer | Refused: the loader rejects the declaration | `contract_loader.rs:3097`; `retained_by_clause.rs` "Never beside a return-code disposition" | CLASS1-UNDECLARABLE-RETAINERS (amended here with the acceptance conditions) |
| Case 4. Opposite success polarity with the list premise | Met for `add_item_to_array` (`ne 0` consumes; `cjson_list_invariant`) | `cjson.qv:282-290` | — |
| **Holdout** (ChunkIO `cio_chunk_close_stream → cio_chunk_close`) | Open: the lifecycle profile composes paths 0 and 1 of 4. The pinned route's `FilesystemChunkClose` and `UnsupportedClose` composition families keep OS custody unresolved, so the rows stay `Unknown` with nine legs outstanding | `composition_source.rs:103-117`; W43 report | CHUNK-LIFECYCLE-CLOSE-PATHS-UNCOVERED (registered) |
| **Component interface**: one account reused across test, store, wrapper and import | Partly present as four separate derivations (rules 11r, 12s, W4/4b, 4c) | Design page, sections 1–3 | **CALL-BOUNDARY-ACCOUNT-RECORD** (new) |
| Publication of partial per-call evidence | Absent; the row join (`composition.rs`) cannot supply it, by design | Design page, section 5 | CALL-BOUNDARY-ACCOUNT-RECORD |
| **Acceptance measurement** | Skeleton script and tests only | This card | **CALL-BOUNDARY-ACCEPTANCE-HARNESS** (new) |

## Cards, sizes and order

Sizes: **S**, one hook and one narrow rule; **M**, a route arm or a loader
widening with Lean and a measurement; **L**, a cross-route record or several
hooks with Lean. The order follows dependency.

| Order | Card | Size | Depends on | Closes |
|---|---|---|---|---|
| 0 | SLOT-POINTEE-RESULT-STORED-BACK, RELATIONAL-INIT-DECLARATOR, QUANT-LIVE-NULLABLE-OWNER, CROSS-UNIT-OBLIGATION-CARRY | in flight | — | Case 1 hand-back, case 2 initialiser, §3 agreement, case 3 obligations |
| 1 | CALL-BOUNDARY-ACCEPTANCE-HARNESS (new) | M | none (better after 0) | Fixtures for cases 1–2 and the controls, the manifest, and the script wired to the opt-in current and fluent-bit-system reports; postconditions read `unavailable` until 2 |
| 2 | CALL-BOUNDARY-ACCOUNT-RECORD (new) | L | 1, to show no verdict moves (P1) | Per-call accounts (frame, classes, duties, evidence class) published from route G's own decisions; wrapper equivalence becomes measurable |
| 3 | CROSS-UNIT-DISPOSITION-CARRY (new) | M | CROSS-UNIT-OBLIGATION-CARRY, 2 | Case 3's cross-unit variant through rule 4c instead of a separate declaration |
| 4 | CLASS1-UNDECLARABLE-RETAINERS, member `add_item_to_object` (amended) | M–L | 2 (two effects in one account); C04.5.1 for the `false`/`true` actuals | Case 4 |
| 5 | CFL-RESULT-NULLNESS-HANDOFF, CG23-DISPOSITION-TEST-POSITIONS remainder, SLOT-MOVE-RETURN-CODE-SPLIT (all registered) | M, M per position, S | none; the harness measures them | Pointer-nullness classes, further test positions, slot moves inside classes |
| 6 | CHUNK-LIFECYCLE-CLOSE-PATHS-UNCOVERED (registered) | L | 3 and 4, as the review orders it | Holdout |

## Soundness

None found. Every gap on the map is a refusal (`Unknown`), and every refusal
was read as the fail-closed outcome. The CTraces pin states `nonnull`
although the insert tolerates NULL. Its comment records why: rule 11r(5)
compares the classes exactly. That is the refusing direction for callers.

## Measurement

The card changes no analyser input: the diff is prose, one Python script and
its tests. No row can move, so there is no `measure-prediction` block and no
opt-in current or system run. The pinned routes (`quirin-audit measure
--declared`) cannot run on this host, and nothing is recorded for them.

## Gate

`python3 scripts/gate_scope.py --base af33ab17f`, recorded in
[gate/gate.json](gate/gate.json). The scope reaches the seven
`quirin-audit-plugin-measure` test targets that walk `scripts/**`, fmt,
Clippy and the Python suite. No Lean or provider step is selected. The first
run failed on the card's own stale `docs/reports/INDEX.md`; the index was
regenerated (`scripts/build_docs_index.py`) and the gate rerun. Also run:
report hygiene, the LLP64 fixture scan (no C fixture in the diff), the
generators `gen_rule_docs.py` and `gen_lean_roots.py` (no change), and
`apply_amendments.py --check --profiles-base af33ab17f` (exit 0).

## Follow-ups

Registered: CALL-BOUNDARY-ACCEPTANCE-HARNESS, CALL-BOUNDARY-ACCOUNT-RECORD,
CROSS-UNIT-DISPOSITION-CARRY. Amended: CLASS1-UNDECLARABLE-RETAINERS
(case 4's acceptance conditions) and ARM-OBLIGATIONS-CROSS-UNIT-AND-THREADS
(case 3's withdrawal conditions, and the in-flight card). In-flight sibling
cards are not registered here; each registers or retires its own entry.
