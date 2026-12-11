# CTP-4: Sequential, Bit-field Concurrency, and Atomic Publication Proof Legs

Card `CTP-4` binds all eight CT cases in the `sequential` (`CT06`, `CT08`, `CT09`, `CT11`, `CT21`, `CT42`), `bitfield_concurrency` (`CT10`), and `atomic_publication` (`CT41`) routes via **route (b)** (new binding patterns over existing audited Lean models, following `CT07`'s ledger-binding precedent). Eight new Lean modules (`proof/QCore/Ct06AliasIdentity.lean`, `Ct08OverlapWrite.lean`, `Ct09RecordFields.lean`, `Ct10BitfieldWrites.lean`, `Ct11SharedAliasWrite.lean`, `Ct21UndischargedPack.lean`, `Ct41VolatilePublication.lean`, `Ct42SharedProtocolCell.lean`) and eight audits (`proof/AuditCt*.lean`) instantiate existing audited theorems on each case's exact derived model object, pinned by wrapping `u64` digests cross-checked in both directions by `compiler/tests/proof_leg_digests.rs`. All eight Rust legs live in `compiler/tests/ctp4_proof_legs.rs`, each reading its own `compiler/tests/fixtures/ct/CT<N>/case.{qr,c}` through the real pipeline, checking agreement with the Lean decision procedure and digest, and exercising attribution/boundary controls. No files under `crates/*/src` or `compiler/src` changed. `docs/reevaluation/ct_manifest.json` advances `proof` from `5/50` to `13/50` (`+8`), backed by `docs/reports/ctp-4-sequential-bitfield-atomic/ct_stage_evidence.json`; `docs/STATUS.md` is left to the integrator after merging all five CTP cards.

## 1. Per-case probe table

| Case | Route | Expected text | Executed stages at base | Existing Lean module(s) | Binding route | Outcome |
|---|---|---|---|---|---|---|
| CT06 | `sequential` (`reject`) | Still same permission identity | `parse`, `elaborate` | `QCore.SlicePermissions`, `QCore.StringConcat` | Route (b): lowered `StringProgram` loan windows -> `excludedRelease` | **Bound** |
| CT08 | `sequential` (`reject`) | Reject or analyzer potential/unknown | `parse`, `elaborate` | `QCore.SlicePermissions` | Route (b): lowered `StringProgram` range loans -> `excludedStore` | **Bound** |
| CT09 | `sequential` (`sequential_sanitized`) | Accept only after layout/access proof | `parse`, `elaborate`, `sequential_whole_program`, `sequential_reference_execution`, `c_emission`, `native_execution`, `native_sanitized` | `QCore.SourceRecord` | Route (b): checked `StandardBuffer` record declaration/assignments -> `admitType`, `construct`, `project` | **Bound (access proof only)** |
| CT10 | `bitfield_concurrency` (`bitfield_reject`) | Reject independent concurrent writes | `parse`, `elaborate`, `footprint_lowering`, `footprint_check` | `QCore.BitfieldSourceConcurrency`, `QCore.DisjointFootprint` | Route (b): lowered `FootprintProgram` `FieldStorage::BitfieldUnit` -> `sourceDecision` | **Bound (under `SuccessfulTaskWindow`)** |
| CT11 | `sequential` (`reject`) | Reject | `parse`, `elaborate` | `QCore.SlicePermissions`, `QCore.StringConcat` | Route (b): lowered `StringProgram` whole-extent loan -> `excludedStore` / `excluded` | **Bound** |
| CT21 | `sequential` (`reject`) | Reject | `parse`, `elaborate` | `QCore.ErrorRegion` | Route (b): parsed `ErrorRegion` + `read_catch_headers` -> `RegionOp` / `evalCatchHandler` | **Bound** |
| CT41 | `atomic_publication` (`no_synchronization_proof`) | No synchronization proof | `parse`, `atomic_publication_check` (`tool_gate: ["clang"]`) | `QCore.AtomicPublication` | Route (b): C11 gateway `extract_atomic_publication_source` / `check_atomic_publication_source` -> `Program` | **Bound (`tool_gate: ["clang"]`)** |
| CT42 | `sequential` (`reject`) | Preserve shared protocol-cell identity | `parse`, `elaborate`, `sequential_whole_program` | `QCore.SocketCellRoute`, `QCore.SocketFootprint`, `QCore.DisjointFootprint` | Route (b): lowered `SocketProgram` + `derive_socket_cells` -> `run` / `question` | **Bound** |

## 2. Bound cases: theorems, legs, controls, and scope disclosures

Every Rust leg is a top-level `#[test]` in `compiler/tests/ctp4_proof_legs.rs`, cross-checked against its Lean digest theorem by `compiler/tests/proof_leg_digests.rs` (13 Lean pins, 14 Rust constants) and verified live against its own fixture by `compiler/tests/ct_corpus.rs::proof_gated_cases_name_a_live_test_that_reads_the_cases_own_fixture`.

### CT06 (`QCore.Ct06AliasIdentity`, `AuditCt06AliasIdentity.lean`)
- **Route**: (b) — sequential loan-window binding over `QCore.SlicePermissions`.
- **Digest pin**: `ct06_loan_digest = 9374005684968226711`.
- **Theorems**: `ct06_alias_alone_blocks_release` (instantiates `a_release_is_refused_for_any_live_loan` on `same` at index 6), `ct06_alias_copy_blocks_release`, `ct06_original_view_alone_is_already_ended`, `ct06_release_after_alias_last_read_is_admitted`, `ct06_other_buffer_release_is_admitted`.
- **Rust leg**: `ct06_artifact_is_the_lean_proved_alias_identity_shape` lowers `CT06/case.qr` via `lower_source_string`, derives `view` (`[3, 5]`) and its slice copy `same` (`[5, 7]`) plus `drop store` at index 6, verifies `check_string_program` and `compile_files` refuse `Q078` naming `same`.
- **Controls**: `no_copy.qr` (admits in both Lean and Rust — `view` ended before index 6), `copy_read_first.qr` (admits in both), unrelated buffer `"other"` (admits in Lean).
- **Covered part**: immutable shared view copy inside one sequential entry; owning copies, mutable aliases, and cross-thread aliases remain outside the route's scope.

### CT08 (`QCore.Ct08OverlapWrite`, `AuditCt08OverlapWrite.lean`)
- **Route**: (b) — sequential range-wise loan-overlap binding over `QCore.SlicePermissions`.
- **Digest pin**: `ct08_overlap_digest = 16591810545396600341`.
- **Theorems**: `ct08_loans_partition_byte_one` (instantiates `disjoint_loans_partition_their_writes` showing `head` `[0, 2)` refuses byte 1 while `tail` `[4, 6)` admits it), `ct08_overlapping_write_is_refused`, `ct08_disjoint_middle_write_is_admitted` (instantiates `a_write_outside_both_loans_is_admitted`), `ct08_write_after_loans_is_admitted`.
- **Rust leg**: `ct08_artifact_is_the_lean_proved_overlap_write_shape` lowers `CT08/case.qr`, cross-checks `overlaps` against production `qcore_core::std_string::ranges_overlap`, verifies `Q078` refusal naming `head`'s `[0, 2)`.
- **Controls**: `disjoint.qr` (byte 2 outside both loans, admits), `no_loan.qr` (admits).
- **Covered part**: the Reject arm on constant check-time byte ranges in one sequential entry.

### CT09 (`QCore.Ct09RecordFields`, `AuditCt09RecordFields.lean`)
- **Route**: (b) — sequential record access-proof binding over `QCore.SourceRecord`.
- **Digest pin**: `ct09_record_digest = 280867379245354406`.
- **Theorems**: `ct09_type_is_admitted`, `ct09_p_distinct_fields_read_their_own_values`, `ct09_q_reordered_fields_read_their_own_values` (instantiating `two_distinct_fields_read_their_own_values` and `projection_returns_what_construction_supplied`), `ct09_undeclared_field_projection_is_none`, `ct09_duplicate_field_type_is_refused`, `ct09_incomplete_construction_is_refused`.
- **Rust leg**: `ct09_artifact_is_the_lean_proved_record_access_shape` compiles `CT09/case.qr` via `compile_files`, reads `Point` and both constructions `p` and `q` out of `CheckedSourceModule::StandardBuffer`, drives `source_record::{admit_type, construct, project}`, and checks all five projections.
- **Controls**: `bad_field.qr` (`Q052` cascade in Rust, `none` in Lean), duplicate field name (`admit_type` refusal), incomplete construction (`construct` refusal).
- **Partial-coverage disclosure (`AGGREGATE-CT09-LAYOUT`, follow-up `CT09-PROOF-LAYOUT-UNPROVED`)**: this proof row covers the **access proof** only (type formation, total construction, distinct field projection). The C struct **layout** leg remains an executed sanitized native observation (`run_sequential_sanitized`), not a proof.

### CT10 (`QCore.Ct10BitfieldWrites`, `AuditCt10BitfieldWrites.lean`)
- **Route**: (b) — bit-field concurrency footprint binding over `QCore.BitfieldSourceConcurrency`.
- **Digest pin**: `ct10_bitfield_digest = 10269183562563513410`.
- **Theorems**: `ct10_adjacent_bitfields_are_refused`, `ct10_rust_refuses_under_successful_window` (conditional on `SuccessfulTaskWindow` and `RustCorrespondence`), `ct10_distinct_units_control_is_admitted`, `ct10_addressable_fields_control_is_admitted`, `ct10_sequentialized_control_answers_none`.
- **Rust leg**: `ct10_artifact_is_the_lean_proved_bitfield_conflict_shape` lowers `CT10/case.qr` via `lower_source_bitfield_tasks`, reads `FieldStorage::BitfieldUnit` layouts from `FootprintProgram`, verifies `check_disjoint_footprint_program` and `compile_files` refuse `Q661` (`SharedBitfieldUnit`).
- **Controls**: `addressable.qr` (admits), `distinct_units.qr` (admits), sequentialized window (`none`).
- **Explicit premise disclosure**: conditional on `SuccessfulTaskWindow` (all spawns and joins succeed — `CT10-TASK-FAILURE-LIFETIME`) and `DeclaredRecordLayout`.

### CT11 (`QCore.Ct11SharedAliasWrite`, `AuditCt11SharedAliasWrite.lean`)
- **Route**: (b) — sequential whole-extent shared-alias exclusion binding over `QCore.SlicePermissions` and `QCore.StringConcat`.
- **Digest pin**: `ct11_alias_write_digest = 4479618397913269662`.
- **Theorems**: `ct11_write_while_shared_alias_lives_is_refused` (instantiates `a_write_inside_a_live_loan_is_refused`), `ct11_agrees_with_shipped_whole_extent_rule` (instantiates `the_whole_extent_decision_is_the_shipped_one`), `ct11_write_before_alias_is_admitted`, `ct11_write_after_alias_is_admitted`, `ct11_write_other_buffer_is_admitted`.
- **Rust leg**: `ct11_artifact_is_the_lean_proved_shared_alias_write_shape` lowers `CT11/case.qr`, verifies the offending store at index 4 conflicts with `view` (`[3, 5]`, `[0, 2)`), verifies `Q078` refusal.
- **Controls**: `write_before_alias.qr` (admits), `write_after_alias.qr` (admits), unrelated buffer `"other"`.
- **Covered part**: local immutable shared alias over an owned byte buffer inside one entry.

### CT21 (`QCore.Ct21UndischargedPack`, `AuditCt21UndischargedPack.lean`)
- **Route**: (b) — sequential error-region cleanup-pack linearity binding over `QCore.ErrorRegion`.
- **Digest pin**: `ct21_pack_digest = 12403944666365507155`.
- **Theorems**: general `opening_without_discharge_is_refused`, `opening_with_one_discharge_is_admitted`, `double_discharge_is_refused`; CT21 instantiations `ct21_cannot_catch_without_open` (via `live_obligations_cannot_be_abandoned`), `ct21_undischarged_opening_is_refused`, `ct21_discharged_control_is_admitted`, `ct21_double_discharge_control_is_refused`.
- **Rust leg**: `ct21_artifact_is_the_lean_proved_undischarged_pack_shape` parses `CT21/case.qr` via `parse_source_program` and `read_catch_headers`, constructs `RegionOp::ErrorRegion`, verifies `analyze_error_regions` and `compile_files` refuse `Q305`, and cross-checks the derived `RegionOp` IR of `discharged.qr` against `compile_files`'s `CheckedFunction::region_operations`.
- **Controls**: `discharged.qr` (1 discharge, admits in Lean and Rust), `unopened.qr` (`Q306` in Rust, `¬ CatchWithoutOpen` in Lean), double discharge (`none` in Lean).

### CT41 (`QCore.Ct41VolatilePublication`, `AuditCt41VolatilePublication.lean`)
- **Route**: (b) — atomic-publication C-artifact binding over `QCore.AtomicPublication`, discharging `CT41-PROOF-NOT-BOUND-TO-THE-CASE-ARTIFACT`.
- **Digest pin**: `ct41_program_digest = 10852862239587479622`.
- **Theorems**: `ct41_has_no_synchronizes_with_edge` (via `volatile_has_no_synchronizes_with_edge`), `ct41_has_no_payload_happens_before_path` (via `non_atomic_completion_has_no_payload_path`), plus control theorems `ct41_plain_control_has_no_payload_path`, `ct41_release_acquire_control_orders_payload`, `ct41_relaxed_store_control_has_no_payload_path`, `ct41_relaxed_load_control_has_no_payload_path`.
- **Rust leg**: `ct41_artifact_is_the_lean_proved_volatile_publication_shape` checks the Clang-free model and digest pin unconditionally, and under Clang 18+ (`tool_gate: ["clang"]`) validates `CT41/case.c` through `validate_unrestricted_c11`, `extract_atomic_publication_source`, and `check_atomic_publication_source`, asserting `VolatileFlagHasNoSynchronization` and reconstructing the `Program` term.
- **Controls**: `plain.c` (`PlainFlagHasNoSynchronization`), `release_acquire.c` (extracts and checks), `relaxed_store.c` (`StoreIsNotRelease`), `relaxed_load.c` (`LoadIsNotAcquire`).
- **Explicit premises**: caller-declared one-shot bounds (`[1, 1]`, `CT41-BOUNDS-ARE-CALLER-DECLARED-PREMISES`), faithful Clang AST extraction, and Lean-to-Rust correspondence (constraint 28).

### CT42 (`QCore.Ct42SharedProtocolCell`, `AuditCt42SharedProtocolCell.lean`)
- **Route**: (b) — sequential socket protocol-cell derivation binding over `QCore.SocketCellRoute` and `QCore.SocketFootprint`.
- **Digest pin**: `ct42_cell_digest = 15347347565149455319`.
- **Theorems**: `ct42_accepted_pair_is_refused`, `ct42_reversed_question_is_refused` (via `the_question_is_symmetric`), `ct42_projection_stamps_no_declared_identity`, `ct42_listener_control_is_admitted`, `ct42_two_connections_control_is_admitted`, `ct42_datagram_pair_control_is_admitted`.
- **Rust leg**: `ct42_artifact_is_the_lean_proved_shared_protocol_cell_shape` lowers `CT42/case.qr` via `lower_source_socket`, runs the transcribed `SocketFootprint.run` and cross-checks every socket's cell against production `derive_socket_cells`, and verifies `check_socket_cells` and `compile_files` refuse `Q664` (`SharedProtocolCell`).
- **Controls**: `listener_question.qr` (admits), `two_connections.qr` (admits), `datagram_pair.qr` (admits).
- **Scope disclosure**: connection-cell reading routed by `CT42-CELL-ROUTE` (wave 39) over one flat single-threaded sequence; `dup`-like aliasing (`CT42-CELL-DUP-SOURCE`) and the C-twin arm (`CT-CTWIN-DESCRIPTOR`) remain outside scope.

## 3. Findings

1. **`ct_corpus.rs::proof_gated_cases_name_a_live_test_that_reads_the_cases_own_fixture` assumed every proof-gated fixture is `case.qr`.** For C-artifact cases (`CT41/case.c`), the test needed to check `case.c` when present and `case.qr` otherwise. Updated in `compiler/tests/ct_corpus.rs`.
2. **`test_gate_scope_census::test_the_census_covers_the_suite` 90% threshold.** Adding eight separate integration-test binaries pushed workspace units from 800 to 808 (`727` not `> 727.2`). Consolidating the eight legs into one binary (`compiler/tests/ctp4_proof_legs.rs`) keeps workspace units at 801 (`727 > 720.9`) while preserving one named top-level `#[test]` per case.
3. **First-attempt transcription bug in CT06/CT08/CT11 (fixed, no model disagreement).** In the initial commit (`4925620cf`), the Rust test helper read only the second tuple element of `qcore_core::std_string::view_window_names` (`contributed`, which is empty outside loops) instead of concatenating `(shallow, contributed)` (`view_uses_at_any_depth`). Fixing that transcription in `538c93927` made all three fixtures reproduce their exact Lean terms and digests without altering any Lean theorem or numeral.

## 4. Files likely to conflict on merge

- `docs/reevaluation/ct_manifest.json` (only CT06, CT08, CT09, CT10, CT11, CT21, CT41, CT42 `proof` stage entries touched)
- `docs/reviews/r0_3/acceptance.json` (regenerated by `scripts/ct_stage_summary.py --write`)
- `scripts/ct_stage_summary.py` (`EVIDENCE_FILES` append)
- `compiler/tests/ct_corpus.rs` (`PROOF_GATED_CASES`, `RUNNER_REGISTRY`, `EVIDENCE_FILES`, `case.c` check in `proof_gated_cases_name_a_live_test_that_reads_the_cases_own_fixture`)
- `compiler/tests/proof_leg_digests.rs` (`CASES_WITH_A_DIGEST_PIN` and inventory count `13`/`14`)
- `proof/QCore.lean` and `proof/AuditAll.lean` (regenerated via `python3 scripts/gen_lean_roots.py`)
- `docs/reports/INDEX.md` (regenerated via `python3 scripts/build_docs_index.py`)

## 5. Gate evidence

Measured tip: `c680cebbd` (base `97501e6b8`). Earlier failed attempts on `4925620cf` (`private/gate/gate.json`, exit 1: `rust-suite` 54 passed / 6 failed, `python` 878 tests / 16 failed) and `f5ee08784` (`private/gate-3/gate.json`, exit 1: `rust-suite` 86 passed / 1 failed, `python` 878 passed) were fixed before the passing run below.

| Step | Command | Exit | Counts | Log / receipt |
|---|---|---|---|---|
| Scoped card gate | `sh .../env.sh python3 scripts/gate_scope.py --base 97501e6b8 --out private/gate-4` | 0 | 9/9 steps passed | `private/gate-4/gate.json` |
| — `submodules` | `git submodule status --recursive` | 0 | 1 submodule clean | `private/gate-4/submodules.log` |
| — `fmt` | `cargo fmt --all -- --check` | 0 | clean | `private/gate-4/fmt.log` |
| — `clippy-*` (4 crates) | `cargo clippy -p <crate> --test <targets> -- -D warnings` | 0 | 0 warnings | `private/gate-4/clippy-*.log` |
| — `lean` | `python3 scripts/check_lean_audits.py` | 0 | **613 audits** (+8) | `private/gate-4/lean.log` |
| — `python` | `python3 -m unittest discover -s scripts/tests` | 0 | 878 tests, 0 failed, 0 skipped | `private/gate-4/python.log` |
| — `rust-suite` | `python3 scripts/run_test_binaries.py --targets ...` | 0 | 14 units, 14 summaries, 87 passed, 0 failed, 0 ignored | `private/gate-4/rust-suite/summary.json` |
| Windows-target Clippy | `cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ctp4_proof_legs --test proof_leg_digests --test ct_corpus -- -D warnings` | 0 | 0 warnings | `private/gate-slot/20261211T040349Z-2837218-build.json` |
