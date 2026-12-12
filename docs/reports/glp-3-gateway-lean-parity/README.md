# GLP-3: Gateway Lean parity for rules 13c, 13i, 13y, 13z, 14g

Card `GLP-3` (branch `card/glp-3`, base `ffdbb3ca4`, measured tip `9c3261fe6`).

## Increment paragraph

**GLP-3 (gateway Lean parity for rules 13c, 13i, 13y, 13z, 14g).** Classified all five assigned gateway rules lacking a `QCore.*` citation on base `ffdbb3ca4`: four are decision rules (D) — `13c`, `13i`, `13y`, `14g` — and one (`13z`) is a declaration and measurement rule (P), exempt from Lean parity. Rule `13i` already had audited Lean parity and vector binding in `QCore.BodyClauseStanding` (`AuditBodyClauseStanding.lean`, `coverage_vectors_hold` bound by `crates/qcore-c-gateway/tests/contract_clause_standing.rs`) and needed only its `**Lean parity.**` citation in `docs/agents/rules/13i.md`. For the remaining three decision rules, added three audited Lean modules with single-source `decision-vectors/1` tables bound directly to the real Rust functions: `QCore.ReferenceBodyValidation` (`AuditReferenceBodyValidation.lean`, 14 theorems, 32 vector rows bound to `legacy_reference_count::validated` for rule `13c`), `QCore.CallbackBodyValidation` (`AuditCallbackBodyValidation.lean`, 15 theorems, 27 vector rows bound to `legacy_callback_route::{invocation_validates, registration_validates}` for rule `13y`), and `QCore.BoundsFrameAndByteView` (`AuditBoundsFrameAndByteView.lean`, 14 theorems, 33 vector rows bound to `index_extent::body_evidence::frame_confirmed` and `index_extent::quant_checks::{byte_types, Analysis::byte_view_of_quant_object}` for rule `14g`). Zero production behaviour or verdict changes (the only edits under `crates/qcore-c-gateway/src/` are three `#[cfg(test)] #[path = ...]` unit-test module hooks). Scoped card gate on `9c3261fe6` passed all 8 steps (641 Lean audits, 918 Python tests, 759 Rust units / 11,026 passed / 0 failed, fmt, clippy, and both reevaluation probes). See `docs/reports/glp-3-gateway-lean-parity/README.md`.

## Rule classification

| Rule | Class | Evidence (rule text and implementation) | Parity outcome |
|---|---|---|---|
| `13c` | **(D)** | "In a unit that defines a keep or drop declaration's body, the declaration stands only where its body validates it, and a withdrawn one keeps refusing." Implemented by `legacy_reference_count::{validated, settle_clauses}`. `QCore.ReferenceCount` previously proved withdrawal refusal only, not structural body validation. | **Discharged**: added `QCore.ReferenceBodyValidation`, `AuditReferenceBodyValidation.lean`, 32 `decision-vectors/1` rows bound to `legacy_reference_count::validated`, and rule citation. |
| `13i` | **(D)** | "Body evidence validates the clauses it compares or reads, never a whole declaration by itself." Implemented by `contract_clause_standing::covers`. | **Discharged (existing module cited)**: `QCore.BodyClauseStanding` (`AuditBodyClauseStanding.lean`) already models `covers` and proves `a_structural_check_covers_only_what_it_reads`, `a_structural_check_never_covers_a_formal`, `nothing_covers_these_clauses`, `legacy_evidence_never_validates_a_lifetime_protocol`, and `coverage_vectors_hold` (bound by `crates/qcore-c-gateway/tests/contract_clause_standing.rs`). Added `**Lean parity.**` citation to `docs/agents/rules/13i.md`. |
| `13y` | **(D)** | "A synchronous invocation or a registration in a parameter holder stands in a unit that defines its body only when the body validates it." Implemented by `legacy_callback_route::{invocation_validates, registration_validates, settle}`. `QCore.CallbackForward` covered only the rule 15w forwarding amendment. | **Discharged**: added `QCore.CallbackBodyValidation`, `AuditCallbackBodyValidation.lean`, 27 `decision-vectors/1` rows bound to `invocation_validates` and `registration_validates`, and rule citation. |
| `13z` | **(P)** | "No declaration reads a callback as benign: the two that did are re-declared, and their callers' `Safe` is corrected." Lists re-declared contracts (`rd_kafka_topic_partition_list_sort`, `msgpack_packer_init`), declared members, intentionally undeclared functions, and pinned corpus/system/slice counts; no standalone decision function implements rule 13z (callback decisions live in rules 13u–13y). | **Exempt (P)**: no Lean module added; kept in the frozen exemption list with reason. |
| `14g` | **(D)** | "Two narrow readings serve the body check: a positive frame check that reads the body's syntax only, and a byte view of a quant object." Implemented by `index_extent::body_evidence::frame_confirmed` (`FrameWalk`) and `index_extent::quant_checks::{byte_types, Analysis::byte_view_of_quant_object}`. `QCore.BoundsBodyStanding` explicitly left the frame walk and byte view unmodeled. | **Discharged**: added `QCore.BoundsFrameAndByteView`, `AuditBoundsFrameAndByteView.lean`, 33 `decision-vectors/1` rows bound to `frame_confirmed`, `byte_types`, and `byte_view_of_quant_object`, and rule citation. |

## What changed, file by file

### Lean modules, generated vectors, and audits
- `proof/QCore/ReferenceBodyValidation.lean` (new): abstract model of rule 13c's structural keep/drop body validation (`Operation`, `ReturnShape`, `Mention`, `returnAdmitted`, `mentionAdmitted`, `mentionTouches`, `bodyValidated`) and 14 theorems.
- `proof/QCore/Vectors/ReferenceBodyValidationVectors.lean` (generated): `return_admitted_vectors_hold`, `return_admitted_vectors_count`, `body_validated_vectors_hold`, `body_validated_vectors_count`.
- `proof/AuditReferenceBodyValidation.lean` (new): audits all 14 theorems plus 4 vector/count theorems.
- `proof/QCore/CallbackBodyValidation.lean` (new): abstract model of rule 13y's direct invocation and parameter-holder registration body checks (`ActualFit`, `actualAdmitted`, `InvocationMention`, `invocationMentionAdmitted`, `invocationValidated`, `RegistrationMention`, `registrationValidated`) and 15 theorems.
- `proof/QCore/Vectors/CallbackBodyValidationVectors.lean` (generated): `actual_admitted_vectors_hold`, `actual_admitted_vectors_count`, `invocation_validated_vectors_hold`, `invocation_validated_vectors_count`, `registration_validated_vectors_hold`, `registration_validated_vectors_count`.
- `proof/AuditCallbackBodyValidation.lean` (new): audits all 15 theorems plus 6 vector/count theorems.
- `proof/QCore/BoundsFrameAndByteView.lean` (new): abstract model of rule 14g's syntactic positive frame check (`FrameUse`, `frameUseAdmitted`, `frameConfirmed`) and byte-type view of a quant object (`ElementType`, `isByteType`, `byteTypes`, `byteViewAdmitted`) and 14 theorems.
- `proof/QCore/Vectors/BoundsFrameAndByteViewVectors.lean` (generated): `frame_use_admitted_vectors_hold`, `frame_use_admitted_vectors_count`, `byte_view_admitted_vectors_hold`, `byte_view_admitted_vectors_count`.
- `proof/AuditBoundsFrameAndByteView.lean` (new): audits all 14 theorems plus 4 vector/count theorems.
- `proof/QCore.lean` (regenerated by `scripts/gen_lean_roots.py`): imports the 3 new modules and 3 new vector modules.

### Single-source decision vectors and Rust bindings
- `crates/qcore-c-gateway/tests/vectors/reference_body_validation.vectors.json` (new): 2 tables (`return_admitted`: 12 rows; `body_validated`: 20 rows).
- `crates/qcore-c-gateway/tests/vectors/callback_body_validation.vectors.json` (new): 3 tables (`actual_admitted`: 6 rows; `invocation_validated`: 11 rows; `registration_validated`: 10 rows).
- `crates/qcore-c-gateway/tests/vectors/bounds_frame_and_byte_view.vectors.json` (new): 2 tables (`frame_use_admitted`: 21 rows; `byte_view_admitted`: 12 rows).
- `crates/qcore-c-gateway/tests/unit/reference_body_validation.rs` (new): runs all 32 rows through `legacy_reference_count::validated` on real token slices and loaded `.qv` forwarding contracts.
- `crates/qcore-c-gateway/tests/unit/callback_body_validation.rs` (new): runs all 27 rows through `legacy_callback_route::{invocation_validates, registration_validates}` on real token slices.
- `crates/qcore-c-gateway/tests/unit/bounds_frame_and_byte_view.rs` (new): runs all 33 rows through `index_extent::body_evidence::frame_confirmed` (on synthetic Clang AST JSON and loaded `.qv` bounds contracts) and `index_extent::quant_checks::{byte_types, Analysis::byte_view_of_quant_object}`.
- **Changes under `crates/*/src/` (test-only hooks, zero production behaviour change):**
  - `crates/qcore-c-gateway/src/legacy_reference_count.rs`: added `#[cfg(test)] #[path = "../tests/unit/reference_body_validation.rs"] mod reference_body_validation_tests;`.
  - `crates/qcore-c-gateway/src/legacy_callback_route.rs`: added `#[cfg(test)] #[path = "../tests/unit/callback_body_validation.rs"] mod callback_body_validation_tests;`.
  - `crates/qcore-c-gateway/src/index_extent.rs`: added `#[cfg(test)] #[path = "../tests/unit/bounds_frame_and_byte_view.rs"] mod bounds_frame_and_byte_view_tests;`.

### Rule documentation
- `docs/agents/rules/13c.md`, `13i.md`, `13y.md`, `14g.md`: appended `**Lean parity.**` sentences without modifying normative rule text.
- `docs/agents/gateway.md`: regenerated via `python3 scripts/gen_rule_docs.py` (`--check` exits 0).
- `docs/reports/glp-3-gateway-lean-parity/README.md`, `integration-amendments.json`, `docs/reports/INDEX.md`: card report, amendments, and regenerated index.

## Theorems added (43 rule theorems + 14 vector/count theorems = 57 audited)

### `QCore.ReferenceBodyValidation` (`AuditReferenceBodyValidation.lean`, 14 theorems)
- `a_missing_name_is_refused`: an unreadable/empty parameter name always refuses.
- `a_goto_is_refused`: any `goto` in the body refuses.
- `an_assigned_formal_is_refused`, `a_stored_formal_is_refused`, `an_address_taken_formal_is_refused`, `an_other_mention_is_refused`: assigning, storing, taking the address of, or otherwise mentioning the formal refuses.
- `an_untouched_body_is_refused`: a body with no touching mention refuses.
- `a_drop_never_returns_a_value`, `an_alias_keep_returns_only_the_formal`, `a_non_alias_keep_never_returns_a_value`: return-statement restrictions by `(op, alias)`.
- `an_unguarded_nullable_drop_never_dereferences`, `an_unguarded_nullable_drop_needs_nullable_forward`: an unguarded nullable drop refuses member accesses and requires forwarding to a declared nullable drop.
- `validated_body_has_no_goto_and_touches_object`: every validated body has a readable name, no `goto`, and a touching mention.
- `withdrawn_declaration_refuses_in_replay`: connects withdrawal to `QCore.ReferenceCount.outcome` (never `Safe`).

### `QCore.CallbackBodyValidation` (`AuditCallbackBodyValidation.lean`, 15 theorems)
- `invocation_missing_name_refused`, `invocation_rebound_formal_refused`, `invocation_null_default_refused`: missing name, rebound callback formal, or null default (rule 57) refuses.
- `invocation_hand_on_refused`, `invocation_stored_refused`, `invocation_wrong_arity_refused`, `invocation_bad_actual_refused`, `invocation_other_mention_refused`: every non-direct-call or mismatched mention refuses.
- `invocation_non_admitted_actual_refused`: rebound parameter, mismatched parameter, supplied actual naming `F`, and `element` actual are all refused.
- `validated_invocation_calls_only_directly`: every validated invocation body has a readable, un-rebound `F`, no null default, and mentions `F` only in matching `F(…)` or `(*F)(…)` calls.
- `registration_missing_name_refused`, `registration_rebound_refused`, `registration_zero_stores_refused`, `registration_non_store_mention_refused`: missing name, rebound formal, zero stores, or any mention other than `H->M = F;` refuses.
- `validated_registration_stores_only_in_holder`: every validated registration body has readable, un-rebound `F` and `H`, at least one store, and mentions `F` only as `H->M = F;`.

### `QCore.BoundsFrameAndByteView` (`AuditBoundsFrameAndByteView.lean`, 14 theorems)
- `reads_frame_refuses_write_through`, `reads_frame_refuses_stronger_callee`, `writes_frame_refuses_move_callee`: frame mode monotonicity and refusal of stronger effects.
- `copy_assign_address_asm_always_refused`, `return_param_needs_relation`, `frame_confirmed_missing_param_or_body_refused`, `frame_confirmed_refuses_inline_asm`, `frame_confirmed_refuses_copy_assign_or_address`: fail-closed syntactic refusals.
- `frame_confirmed_reads_never_writes_or_escalates`: a confirmed `reads` frame contains no write-through or stronger-callee call.
- `frame_use_admitted_monotone`, `frame_confirmed_monotone_in_mode`: confirmation is monotone in `Mode.rank` (`reads ≤ writes ≤ moves`).
- `byte_view_refuses_non_quant_object`, `byte_view_refuses_wider_type`, `byte_view_admitted_iff_quant_and_both_bytes`: byte views are admitted if and only if the target is a quant object and both desugared element types are size-1 C byte types (`char`, `signed char`, `unsigned char`).

## Findings and open items

- **Findings:** None. All 92 decision-vector rows across the 7 tables agreed with the real Rust functions on the first run once test fixtures were properly formed.
- **Open items:** None for GLP-3's five rules (`13c`, `13i`, `13y`, `14g` discharged; `13z` exempt as (P)).

## Integration notes (exemption list and likely conflicts)

- **`scripts/tests/test_gateway_lean_parity.py`** (created by GLP-1, not present on `card/glp-3`):
  - **Remove** from the frozen exemption list: `13c`, `13i`, `13y`, `14g`.
  - **Keep** in the frozen exemption list: `13z` — reason: `declaration and measurement rule (P): lists re-declared callback contracts and pinned corpus/system/slice counts; callback decisions are modeled under rules 13u–13y`.
- **Files likely to conflict on merge** (all generated — resolve by rerunning their generators):
  - `proof/QCore.lean` (`python3 scripts/gen_lean_roots.py`)
  - `docs/agents/gateway.md` (`python3 scripts/gen_rule_docs.py`)
  - `docs/reports/INDEX.md` (`python3 scripts/build_docs_index.py`)

## Gate table

Host Clang: `Ubuntu clang version 21.1.8 (6ubuntu1)` (`x86_64-pc-linux-gnu`).

| Step / command | Exit | Counts / notes | Log / receipt |
|---|---:|---|---|
| `python3 scripts/gen_decision_vectors.py --check` | 0 | 12 vector files, 12 generated Lean modules | stdout |
| `python3 scripts/gen_rule_docs.py --check` | 0 | 309 rule files | stdout |
| `python3 docs/reports/archive/language-and-tooling/windows-ci-llp64-fixtures-2/scripts/llp64_fixture_scan.py <3 new test files>` | 0 | 0 counted, 0 found | stdout |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` (pre-gate check) | 0 | 712 build jobs, **641 Lean audits** | `private/gate-slot/20261212T093954Z-2244433-lean.json` |
| `gate_scope.py --base ffdbb3ca4 --out private/gate` (run 1, cancelled after Python failure) | 1 (python) | `test_every_vector_file_is_audited_in_lean` flagged 7 missing `*_vectors_count` lines in `Audit*.lean`; fixed in `9c3261fe6` | `private/gate/python.log` |
| `gate_scope.py --base ffdbb3ca4 --out private/gate-run2` (final commit `9c3261fe6`) | **0** | **8 steps passed**: `submodules` (1), `fmt` (0), `clippy` (0), `lean` (**641 audits**), `python` (**918 tests**, 0 skipped), `rust-suite` (**759 units, 805 summaries; 11,026 passed; 0 failed; 25 ignored**), `probe-reevaluation_probe` (0), `probe-reevaluation_followup` (0) | `private/gate-run2/gate.json` |
