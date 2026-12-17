#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

"""Card CONFORMANCE-RECONCILIATION: apply the 2026-12-17 reconciliation.

Writes the hand-maintained requirement rows of
`docs/reviews/r0_3/acceptance_matrix.json` and the hand-maintained parts of
`docs/reviews/r0_3/acceptance.json` (findings, open/closed follow-ups, the
run-metadata mirror). It never touches a field `scripts/ct_stage_summary.py`
or `build_matrix.py` derives. Every edit asserts the text it replaces, so a
second run, or a run on a tree that has moved, refuses instead of writing.

Usage: reconcile.py ROOT
"""

import json
import pathlib
import sys

ROOT = pathlib.Path(sys.argv[1]).resolve()
MATRIX = ROOT / "docs/reviews/r0_3/acceptance_matrix.json"
RECORD = ROOT / "docs/reviews/r0_3/acceptance.json"
CARD = "CONFORMANCE-RECONCILIATION"
REPORT = "docs/reports/conformance-reconciliation/README.md"

matrix = json.loads(MATRIX.read_text(encoding="utf-8"))
record = json.loads(RECORD.read_text(encoding="utf-8"))
rows = {row["id"]: row for row in matrix["requirements"]}
findings = {f["id"]: f for f in record["findings"]}

if "reconciliation_2026_12_17" in record:
    sys.exit("already reconciled: acceptance.json carries reconciliation_2026_12_17")

# ----------------------------------------------------------------- row edits
# Each entry: new status (or None), new remaining_boundary, cell edits
# {class: {field: value}} (a None value deletes the field), evidence to add,
# and the one-sentence cause recorded on the row.
ROWS = {
    "R01": dict(
        boundary=(
            "Live IDs are unique lifetimes in TrustedExplicitTrace. V01 found no soundness failure "
            "and closed four coverage gaps. F01 added a finite-domain Rust/Lean correspondence for "
            "this checker (crates/qcore-core/tests/lifetime_correspondence.rs, "
            "proof/AuditLifetimeCorrespondence.lean), which is by its own statement not a "
            "source-to-trace or trace-to-native relation. Still open: no source lowering reaches "
            "check_concurrent (condvar_join::publication_trace builds a ConcurrentProgram from C "
            "condvar shapes in its own unit tests only), no native observation binds the liveness "
            "ledger (CT50's proof-bound address-reuse run binds the scoped-task model, not this "
            "one), no arbitrary-source extraction and no general callback lifetime proof."
        ),
        cells={
            "mechanized": {
                "test_stage": "proof/AuditCycle14.lean, proof/AuditLifetimeCorrespondence.lean via "
                "scripts/check_lean_audits.py; crates/qcore-core/tests/lifetime_correspondence.rs",
                "note": "four destroy-arm theorems plus seven decidable examples (V01); F01's "
                "finite-domain Rust/Lean correspondence for the same checker. No source or native "
                "refinement.",
            },
        },
        evidence=["docs/reports/archive/early-waves/remaining-f01/README.md"],
        cause="F01's finite-domain Rust/Lean correspondence is recorded; the open boundary is "
        "unchanged.",
    ),
    "R02": dict(
        boundary=(
            "ScopedOwnedTasksV1 covers original and worker-fresh Buffer results, worker failure "
            "cleanup, handler rethrow, completed-child custody and distinct generations on address "
            "reuse. T00's finding that no mapped case carries proof or gated sanitized evidence is "
            "superseded: every mapped CT case is now case-bound to a Lean theorem over its own "
            "artifact (50/50; CTP-1..CTP-8, PR-*, PR2-*), and of the task route's 13 natively "
            "executed cases, 4 carry gated sanitized runs (CT03, CT07, CT17, CT49), 5 carry "
            "recorded_not_gated transcripts (CT14, CT16, CT20, CT37, CT50) and 4 carry no "
            "sanitized evidence (CT01, CT12, CT13, CT15). Read-share loans (CT03), disjoint write "
            "leases (CT07), owned error payloads (CT17) and loans across the worker error path "
            "(CT16) are mapped. The checked mutex route has its own child tasks (T03-F, "
            "MUTEX-SHARE-CROSS) but is not composed with ScopedTaskLedger "
            "(MUTEX-SHARE-CROSS-TASK-BUFFER). Still open: source-to-trace and Rust/Lean/native "
            "refinement (each proof leg binds one fixture's digest), nested workers (refused: "
            "spawned workers must be first-order leaf functions), loops inside task scopes (Q500), "
            "general owned graphs, fractional shares beyond CT03's complementary halves, general "
            "control flow and arbitrary native schedules."
        ),
        cells={
            "observation": {
                "note": "13 task-route cases execute natively (CT01, CT03, CT07, CT12, CT13, CT14, "
                "CT15, CT16, CT17, CT20, CT37, CT49, CT50); CT03/CT07/CT17/CT49's sanitized runs "
                "are in the gate (ct_corpus.rs SANITIZED_GATED_CASES), CT14/CT16/CT20/CT37/CT50's "
                "transcripts remain recorded_not_gated, CT01/CT12/CT13/CT15 have none.",
            },
            "mechanized": {
                "test_stage": "proof/AuditCycle14.lean, proof/AuditTaskExecution.lean, "
                "proof/AuditTaskTraceRelation*.lean and the per-case proof-leg audits "
                "(AuditCt01*..AuditCt50*, AuditCtTaskRefusals); compiler/tests/ct*_proof_leg.rs",
                "note": "V02's 19 Lifetime theorems plus one case-bound proof leg per mapped task "
                "case; each binds one artifact's digest, none is a refinement theorem.",
            },
        },
        evidence=[
            "docs/reports/ctp-1-task-failure-alphabet/README.md",
            "docs/reports/ctp-8-ct24-proof/README.md",
            "docs/reports/pr-native-partial-rows/README.md",
            "docs/reports/pr2-ct16-loans/README.md",
            "docs/reports/mutex-share-cross-emission/README.md",
        ],
        cause="T00's 'no proof or gated sanitized evidence' clause is superseded by the CT proof "
        "legs (50/50) and the gated sanitized runs; the status is unchanged because refinement, "
        "nested workers and mutex composition remain open.",
    ),
    "R03": dict(
        status="checked_profile_source_lowered_bounded",
        boundary=(
            "The checked profile discharges GuardFootprintAuthority and SynchronizedCustodyEdges "
            "only inside CheckedMutexInvariantV1. TrustedExplicitTrace still issues both premises "
            "and is unchanged. DeclaredFootprintShape and InvariantPredicateDeclared remain "
            "premises, and the pointwise-atom refinement of the abstract authority total is a "
            "premise, not a theorem. Source lowering exists (T03 source.mutex.guard.v1, T03-F, "
            "T03-GUARD-JOIN, MUTEX-SHARE-CROSS), all eleven mutex CT cases (CT26-CT34, CT46, CT48) "
            "are mapped and case-bound to Lean proofs (CTP-3), and CT26, CT34 (on its control) and "
            "CT46 carry gated sanitized native runs. Still open: no deadlock freedom (CT33's opt-in "
            "rank discipline orders locks and is not a deadlock-freedom proof), condition "
            "variables, rwlocks and try/timed locks are refused by this profile "
            "(UnsupportedSynchronization), no composition with the scoped-task ledger "
            "(MUTEX-SHARE-CROSS-TASK-BUFFER), no contention evidence (the checked trace is a total "
            "order), T03-GUARD-JOIN-O's residuals, no source/Rust/native refinement, no promotion."
        ),
        cells={
            "source": {
                "status": "executed",
                "test_stage": "cargo test -p qcore-frontend --test source_mutex (75); -p "
                "qcore-compiler --test checked_mutex_guards (7), --test ct_corpus, --test "
                "ct_mutex_guard_proof_leg",
                "note": "crates/qcore-frontend/src/source_mutex.rs lowers the guard grammar "
                "(implemented grammars §G02c) onto the unedited checker; every mutex CT case is "
                "mapped.",
            },
            "observation": {
                "status": "executed",
                "test_stage": "crates/qcore-core/tests/unit/mutex_c_emit.rs sanitized native runs; "
                "compiler/tests/ct_corpus.rs gated sanitized CT26, CT34 (control), CT46",
                "note": "the reference execution and the sanitized native run agree; the fork/join "
                "crossing runs clean under ThreadSanitizer. No contention is exercised.",
            },
            "mechanized": {
                "test_stage": "proof/AuditMutexInvariant.lean (118 audited declarations), "
                "proof/AuditCtMutexGuardProofs.lean (65)",
                "note": "the profile's theorems plus one case-bound proof per mutex CT case; "
                "DeclaredFootprintShape and InvariantPredicateDeclared remain premises.",
            },
        },
        evidence=[
            "docs/reports/remaining-t03/README.md",
            "docs/reports/archive/early-waves/remaining-t03-f/README.md",
            "docs/reports/archive/early-waves/remaining-t03-guard-join/README.md",
            "docs/reports/ctp-3-mutex-guard/README.md",
            "docs/reports/mutex-share-cross-emission/README.md",
        ],
        cause="'model only' no longer holds: the profile has a source route, eleven mapped and "
        "proof-bound CT cases and gated sanitized native runs. Not full: deadlock freedom, the "
        "refused synchronization kinds, task-ledger composition, two premises and refinement.",
    ),
    "R04": dict(
        boundary=(
            "On the base sequential route only i32 and unit results are typed and every other "
            "result type rejects at Q020 (crates/qcore-verification/src/driver.rs, OrdinaryTypes). "
            "The source profiles added since widen this per profile: source.scalar-calls.v1 "
            "returns any fixed-width, bool or floating SCALAR, unit or a copyable RECORD, and the "
            "task routes return SCALAR, own<Buffer[<T>]> or RECORD (implemented grammars; "
            "compiler/tests/scalar_types.rs, float_types.rs, source_record.rs, usable_records.rs, "
            "closures.rs, task_record_captures.rs; proof/AuditScalarTypes, AuditFloatTypes, "
            "AuditUsableRecords, AuditSourceRecord, AuditClosures, AuditTaskRecordCaptures). B02's "
            "residual flag is superseded: inconsistent exits are guarded by Q202/Q020 and "
            "call/result mismatch by Q020/Q013. Four Q500-only rows remain (V03 Q500-1..Q500-4; "
            "Q500-4 narrowed by the read-share and lend capture forms) and no test pins their "
            "messages. V03 B-1 and B-2 stand for the base sequential subset. Runtime scalar "
            "branches (source.branch.v1; if/else and match on Result in scalar-calls) and copyable "
            "record call values are admitted; recursion (refused in qcore-core scalar_calls), "
            "indirect and closure-value calls (W48-QR-CLOSURE-VALUES), mutation in scalar-calls "
            "(immutable locals; W48-QR-SCALAR-CALLS-FIELD-WRITE) and general cross-profile "
            "composition remain outside. No type-checker soundness or whole-compiler refinement "
            "theorem."
        ),
        cells={
            "observation": {
                "test_stage": "compiler/tests/source_scalar_calls.rs native_calls_match_reference "
                "(run under the sanitizer flags of native_run), "
                "composed_printing_emits_one_main_and_uses_the_shared_io_path, "
                "native_arithmetic_guards_refuse_faults_in_uncalled_helpers",
            },
        },
        evidence=[
            "docs/reports/pr2-lang-stack-and-raw-pointer/README.md",
            "docs/reports/archive/wave-48/w48-qr-scalar-types-r6/README.md",
            "docs/reports/archive/wave-48/w48-qr-floating-point/README.md",
        ],
        cause="The result-type sentence was stale: newer profiles type scalar, float, record and "
        "buffer results. The observation cell named a test since renamed. Status unchanged.",
    ),
    "R05": dict(
        boundary=(
            "Axis environment validation is unconditional and the closed index/profile limits "
            "remain. V04's F1 and F2 are repaired by D01; V04's F3 (StaticEnvironment::check_located "
            "returns on the first CheckError, so a second bad axis is not named) is retained by "
            "decision as fail-closed. A reduced Lean model states the rule "
            "(proof/QCore/SourceValidation.lean: declaration_validation_independent_of_uses, "
            "accepted_declarations_are_valid); it is not a parser refinement. The 28-row "
            "observation matrix is recorded_not_gated."
        ),
        cells={
            "mechanized": {
                "status": "executed",
                "test_stage": "proof/AuditSourceValidation.lean via scripts/check_lean_audits.py",
                "note": "reduced model of declaration validation; no Rust/parser correspondence.",
            },
        },
        evidence=[],
        cause="The mechanized cell read absent although proof/AuditSourceValidation.lean "
        "(d17be1583) audits the reduced rule; F3 and the ungated observation keep it from full.",
    ),
    "R06": dict(
        boundary=(
            "Nonzero-net positive maximum counts reject. Exact counts remain supplied premises on "
            "the summary API; it carries no allocation-identity discharge, and scalar ledger "
            "balance is not an identity discharge. A source loop now exists (source.loop.v1, `for "
            "NAME in 0..BOUND` on source.buffer.v1 and source.string.v1; "
            "crates/qcore-frontend/src/source_loop.rs, compiler/tests/source_loop.rs, "
            "proof/AuditSourceLoop.lean), but it is checked by exact unrolling of a check-time "
            "constant bound with identity net custody per iteration (Q099) and never reaches "
            "LoopBoundEvidence or summarize_general_loop, so no source program reaches this "
            "requirement's Exact/AtMost vocabulary. `while`, early exit (Q097) and loops inside "
            "task scopes (Q500) are refused. Identity alternatives and arbitrary nonzero-net "
            "upper-bound inference remain unimplemented."
        ),
        cells={
            "source": {
                "note": "source.loop.v1 admits constant-bound `for` loops by exact unrolling with "
                "identity net custody; it does not reach the Exact/AtMost summary vocabulary, so "
                "this requirement's distinction stays unreachable from source. Fail-closed.",
            },
        },
        evidence=["docs/reports/archive/language-and-tooling/loop-v1/README.md"],
        cause="'No source loop is admitted' is stale; the source loop that landed does not reach "
        "this requirement's vocabulary, so the cell stays absent.",
    ),
    "R07": dict(
        boundary=(
            "Full i32/i128 literal extrema are checked in every reachable signed route; arbitrary "
            "expression and result semantics are not added. Constant arithmetic exists only in "
            "the observation route and stays range-checked there. Route (a3), the checked-task "
            "scalar operand, is pinned in both directions: "
            "compiler/tests/source_tasks.rs::actual_native_copy_worker_matches_reference_and_retains_scalar_extrema "
            "value-checks the minimum, the maximum and 42 natively, and "
            "::checked_task_scalar_operand_refuses_literals_one_past_the_i32_extrema (card "
            "CONFORMANCE-RECONCILIATION) pins both out-of-range refusals. A reduced Lean model "
            "states the range rule (SourceValidation.signed_literal_is_in_range); no "
            "parser/Rust/C refinement proof is claimed. The fixed-width and floating-point literal "
            "routes added since are not inventoried under this requirement."
        ),
        cells={
            "source": {
                "test_stage": "cargo test -p qcore-compiler --lib review_r07, --test source_tasks "
                "(actual_native_copy_worker_matches_reference_and_retains_scalar_extrema, "
                "checked_task_scalar_operand_refuses_literals_one_past_the_i32_extrema); -p "
                "qcore-contract --lib review_r07",
                "note": "route (a3) is now pinned for acceptance at both extrema and for refusal one "
                "past each; V06's other probe rows remain recorded_not_gated.",
            },
            "mechanized": {
                "status": "executed",
                "test_stage": "proof/AuditSourceValidation.lean via scripts/check_lean_audits.py",
                "note": "reduced model of the signed range rule with decided examples at the i32 "
                "and i128 minimum; no parser or emitter refinement.",
            },
        },
        evidence=[],
        cause="Route (a3) gains its refusal test in this card and its acceptance test was missed "
        "by V06; the mechanized cell read absent despite AuditSourceValidation.",
    ),
    "R08": dict(
        boundary=(
            "Resource loading, structural retention and observation replay remain separate. "
            "Bounded to the audited capability. E01-B1 is repaired by E01-F1 and E01-F1-RAW "
            "(crates/qcore-c-gateway/src/legacy_enumeration.rs; tests e01_source_enumeration.rs, "
            "e01_f1_raw_tokenizer.rs, e01_denominator_coverage.rs; proof/AuditSourceEnumeration.lean): "
            "macro-expanded definitions are enumerated and a K&R definition gets an explicit "
            "Unknown row, growing the corpus denominator 4,775 -> 4,921; K&R bodies stay "
            "unanalysed (corpus reach 0) and the residuals are E01-F1-O. E01-B2 (header "
            "definitions are outside the audited scope) is a scope statement carried by the "
            "certificate. E02-B1: admission is not evidence that a provider computed anything, so "
            "no Safe result on this route may be attributed to provider analysis. E02-B2/B3/B4 and "
            "E01-F2/F3/F4 still name capabilities that need their own audit "
            "(CONF-OBLIGATION-AUDITS). G03-F1 and G03-F2 are closed by G03-F, with flag-transport "
            "residuals in G03-F-O. Arbitrary contract theorem proving and source "
            "caller-precondition discharge remain open."
        ),
        cells={},
        evidence=[
            "docs/reports/archive/early-waves/remaining-e01-f1/README.md",
            "docs/reports/archive/early-waves/remaining-e01-f1-raw/README.md",
            "docs/reports/archive/early-waves/remaining-g03-f/README.md",
        ],
        cause="E01-B1, G03-F1 and G03-F2 are closed; the other capability audits were never "
        "performed and now have a tracker.",
    ),
    "R09": dict(
        boundary=(
            "The spec's Q7xx row matches the four codes the code emits. The Q020/Q021 split for an "
            "unenforced source contract is retained deliberately (spec §L21) until a "
            "source-contract consumer lands, because the gates do not have the same rejection "
            "coverage. The §L21.1 reason-code vocabulary is implemented (REASON-CODES: "
            "crates/qcore-schemas/src/reason.rs, now fourteen categories, carried by "
            "DerivationIncomplete.category and the audit report's reason_code and bound into the "
            "task digest; crates/qcore-schemas/tests/reason_codes.rs; "
            "proof/AuditReasonCategory.lean, proof/AuditReasonCarrier.lean), and GEN-REASON closed "
            "REASON-CODES-B2 and the reachable B1 surface and implemented B3. Code-level "
            "diagnostic golden tests remain future work (CONF-DIAGNOSTIC-GOLDENS), V07's probe "
            "matrix is recorded_not_gated, and historical reports retain their original "
            "provenance."
        ),
        cells={},
        evidence=[
            "docs/reports/archive/early-waves/remaining-reason-codes/README.md",
            "docs/reports/archive/early-waves/wave9-gen-reason/README.md",
        ],
        cause="The reason-code sentence was stale (REASON-CODES landed 2026-09-08); the golden "
        "tests and the Q020/Q021 split stand.",
    ),
    "R10": dict(
        boundary=(
            "Observation scope/module/bounds substitution rejects; native provenance is declared "
            "trusted evidence and whole-program/source-model refinement remains open. Identity is "
            "provenance, not attestation: the compiler executable, its environment and the "
            "filesystem are trusted. Individual headers are not enumerated - the dependency "
            "closure is bound by effect through preprocessed_source_sha256 under -E -P. The "
            "declared driver is recorded and, on the current route, required to be Clang "
            "(require_clang_driver), never checked for equivalence. The pinned Cycle19 "
            "compatibility route keeps CSourceInput::HistoricalStdin and still takes the first "
            "compile record per file (crates/qcore-audit/src/pinned_route.rs select_exact_unit), a "
            "silent choice among multi-configuration units; the generic configured routes refuse "
            "that choice and the current route analyses every configuration "
            "(CONF-PINNED-ROUTE-CONFIGURATION). The four archived 185-unit artifacts were "
            "re-measured and re-pinned (CORPUS-REPIN, then wave-9 and the live landing baselines). "
            "Syntax and typed-AST phases still read preprocessed text from standard input, so "
            "__builtin_FILE/__builtin_FILE_NAME reject (CONF-GATEWAY-FILE-TRANSPORT). P01-F2 is "
            "closed (embedded-template binding); its residuals are P01-F3-O. Confinement exists "
            "but is not a general OS sandbox: linux-confined-v1 (Landlock plus user and network "
            "namespaces), a cgroup pids quota for a declared max_execution_processes, and "
            "linux-admitted-v1 for admitted checkers (seccomp, Landlock ABI 3, descriptor "
            "closure); no memory/CPU cgroups, no seccomp on the confined profile, no "
            "manifest-declared policy and no confinement of qcore-audit itself (P03-F-O). "
            "Non-Linux refuses rather than partially enforcing; unenforced-legacy is still the "
            "default, now selectable by configuration."
        ),
        cells={},
        evidence=[
            "docs/reports/corpus-repin/README.md",
            "docs/reports/archive/early-waves/remaining-p01-f2/README.md",
            "docs/reports/archive/early-waves/remaining-p03/README.md",
            "docs/reports/archive/early-waves/remaining-p03-f/README.md",
            "docs/reports/provider-launch-isolation/README.md",
        ],
        cause="P01-F2, P03 and CORPUS-REPIN are closed and seccomp exists for admitted checkers; "
        "the pinned route's configuration choice and stdin transport stand.",
    ),
    "W01": dict(
        boundary=(
            "Premise 8 (the base must be a name the projection never binds) is what keeps a "
            "use-after-free read from becoming custody-neutral. Two premises are assumed, not "
            "proved: declaration completeness and C effective types. The reader is still a "
            "hand-written declaration reader over the preprocessed token stream, not Clang's "
            "parser, beside a Clang-typed statement fallback added by later gateway rules. C02-P "
            "landed (crates/qcore-c-gateway/src/borrowed_actual.rs, "
            "tests/borrowed_field_actuals.rs, proof/QCore/BorrowedActual.lean) with residuals in "
            "C02-P-ALIAS-O. The four archived 185-unit artifacts were re-measured by CORPUS-REPIN "
            "(23 functions Unknown -> Safe from this classification, no unit promoted at that "
            "pin); the corpus figures since are the live baselines in docs/STATUS.md. The "
            "CMetrics observation is a frozen profile and was not re-measured here."
        ),
        cells={
            "source": {
                "test_stage": "cargo test -p qcore-c-gateway --test typed_field_access (14 "
                "public-API acceptance tests) and the module tests",
            },
        },
        evidence=[
            "docs/reports/archive/early-waves/remaining-c02-p/README.md",
            "docs/reports/corpus-repin/README.md",
        ],
        cause="The archived artifacts were re-measured and C02-P landed; the assumed premises "
        "stand.",
    ),
    "W02": dict(
        boundary=(
            "Process separation bounds how a provider runs, not what its output may mean: the "
            "registry still refuses every protocol-v1 Safe proposal and downgrades unchecked "
            "Unsafe to Unknown (QP010), and a user-attached checker's uncertified claim is Pending "
            "(plugin-claim-uncertified). P01-F2 is closed: crates/qcore-verifier-host/src/"
            "embedded_template.rs binds installed manifests to the executable's embedded template "
            "(tests/package_identity.rs); the check-to-dispatch window and per-dispatch cost are "
            "P01-F3-O, and forged executables are addressed only for admitted releases by "
            "publisher signatures (provider-launch-auth). Enforcement is Linux-only and refuses "
            "rather than partially enforcing; profiles are selected by configuration and "
            "unenforced-legacy is still the default. RLIMIT_NPROC is per real UID; a per-execution "
            "cgroup pids quota exists for a declared max_execution_processes. linux-confined-v1 "
            "and linux-admitted-v1 confine filesystem and network (and, for admitted checkers, "
            "system calls); the rest is P03-F-O. Reproducibility is relative to the recorded "
            "source tree, lockfile, toolchain and target directory only."
        ),
        cells={},
        evidence=[
            "docs/reports/archive/early-waves/remaining-p01-f2/README.md",
            "docs/reports/archive/early-waves/remaining-p03-f/README.md",
            "docs/reports/provider-launch-isolation/README.md",
        ],
        cause="P01-F2 and P03 are closed and seccomp exists for admitted checkers; the default and "
        "the P03-F-O residuals stand.",
    ),
    "W03": dict(
        boundary=(
            "This is an Unknown-heavy withdrawal of unsupported claims, not a finding about "
            "ChunkIO, and no raw unit is promoted; these units also appear in the pinned Cycle19 "
            "corpus under a different profile and orchestration. G03-F1 and G03-F2 are closed by "
            "G03-F: PROFILE_MANIFEST_VERSION 2 admits a checkout-root source set "
            "(crates/qcore-schemas/src/profile.rs; crates/qcore-audit/tests/root_source_set.rs; "
            "proof/AuditSourceRootAdmission.lean), and contract/profiles/libevent-core audits "
            "Libevent's unmodified CMake database narrowed by a declared object prefix. Residuals "
            "are G03-F-O (-ffast-math, -Ofast, bare -O, -fvisibility=hidden and -flto refused by "
            "name; the -O3 identity finding). The chunkio-core and libevent-core profiles are "
            "frozen and were not re-measured here."
        ),
        cells={},
        evidence=["docs/reports/archive/early-waves/remaining-g03-f/README.md"],
        cause="G03-F1 and G03-F2 are closed.",
    ),
    "W04": dict(
        boundary=(
            "Scoped to one capability. E01-B1 is repaired by E01-F1/E01-F1-RAW (see R08); its "
            "residuals are E01-F1-O. E02-B1: admission is not evidence that the provider computed "
            "anything; the witness is compared to the core's own sealed import, so no Safe result "
            "on this route may be attributed to provider analysis. E02-B2 pins that "
            "BooleanFieldSourceTask::check returning a whole coverage set is sound only because "
            "its derivation emits exactly one obligation. E01-F2/F3/F4 and E02-F1/F2/F3 name the "
            "capabilities and transports still to be audited (CONF-OBLIGATION-AUDITS)."
        ),
        cells={},
        evidence=["docs/reports/archive/early-waves/remaining-e01-f1/README.md"],
        cause="E01-B1 is closed; the other audits stand and now have a tracker.",
    ),
    "W05": dict(
        boundary=(
            "See R10's boundary. G01's census stands for the pinned compatibility route, which "
            "still takes the first compile record per file; the generic configured route refuses "
            "multi-configuration files and the current route analyses every configuration. Making "
            "the pinned route choose explicitly changes which units the pinned audit analyzes and "
            "is a deliberate pin update (CONF-PINNED-ROUTE-CONFIGURATION)."
        ),
        cells={},
        evidence=[],
        cause="The current route now analyses every configuration; the pinned route's silent "
        "choice stands.",
    ),
    "W06": dict(
        boundary=(
            "Attribution only: no diagnostic code changed and nothing was promoted. V07's "
            "separate finding stands unrepaired by decision - the task route rejects an "
            "unenforced source contract with Q020 where the sequential route uses Q021, and it "
            "also refuses an empty `contract { }`; both directions are conservative. V04-F3 "
            "(first-error-only reporting) is retained. The reason-code vocabulary is implemented "
            "on both carriers (REASON-CODES; see R09). The probe replay is recorded_not_gated."
        ),
        cells={},
        evidence=["docs/reports/archive/early-waves/remaining-reason-codes/README.md"],
        cause="The reason-code sentence was stale.",
    ),
    "W07": dict(
        boundary=(
            "The 38-row premise inventory (docs/reports/remaining-o00/premises.json) has not been "
            "re-censused since 2026-09-07, although individual blockers were addressed by later "
            "cards (CONF-O00-RECENSUS). O04 and its successors exceeded the recommendation: O04 "
            "discharged the early-return arms on the real bodies, O04-ARMS and O04-TRACE extended "
            "it, and O04-ARMS-O records the constructor discharged on production in wave 20 while "
            "the unit reach stands; docs/STATUS.md last records flb_input_chunk_create "
            "function-level Unknown at W45-FB-RETRY-LIFETIME. The archived 185-unit artifacts were "
            "re-pinned. No mechanized premise inventory exists."
        ),
        cells={
            "source": {
                "status": "executed",
                "test_stage": "cargo test -p qcore-c-gateway --test o04_constructor_caller, --test "
                "o04_arms, --test o04_trace",
                "note": "O00-B01 no longer holds: the constructor call reaches the declared "
                "cio_chunk_open contract on the byte-verbatim regions; function-level status stays "
                "as docs/STATUS.md records it.",
            },
        },
        evidence=[
            "docs/reports/archive/early-waves/remaining-o04/README.md",
            "docs/reports/archive/early-waves/remaining-o04-arms/README.md",
            "docs/reports/archive/early-waves/remaining-o04-trace/README.md",
        ],
        cause="O00-B01 is superseded by O04 and its successors; the inventory itself was never "
        "re-censused.",
    ),
}

assert set(ROWS) == set(rows), sorted(set(rows) ^ set(ROWS))
for row_id, edit in ROWS.items():
    row = rows[row_id]
    if edit.get("status"):
        row["acceptance_status"] = edit["status"]
    row["remaining_boundary"] = edit["boundary"]
    for cls, fields in edit["cells"].items():
        cell = row["support"][cls]
        for key, value in fields.items():
            if value is None:
                cell.pop(key, None)
            else:
                cell[key] = value
    for path in edit["evidence"]:
        assert (ROOT / path).is_file(), path
        if path not in row["wave_evidence"]:
            row["wave_evidence"].append(path)
    row["reconciled_2026_12_17"] = {"card": CARD, "report": REPORT, "cause": edit["cause"]}
    if row_id in findings:
        finding = findings[row_id]
        finding["status"] = row["acceptance_status"]
        finding["remaining_boundary"] = row["remaining_boundary"]
        for path in edit["evidence"]:
            if path not in finding["evidence"]:
                finding["evidence"].append(path)

# ------------------------------------------------------------- follow-ups
CLOSED = [
    ("CORPUS-REPIN", ["CORPUS-REPIN", "O04-ARMS", "wave-9 corpus"],
     ["docs/reports/corpus-repin/README.md",
      "docs/reports/archive/early-waves/wave9-corpus/README.md"],
     "The four archived 185-unit artifacts were re-measured and deliberately re-pinned "
     "(2026-09-08), re-pinned again in wave 9, and the corpus is now measured by the live "
     "landing baselines in docs/STATUS.md.", []),
    ("E01-F1", ["E01-F1", "E01-F1-RAW", "E01-TAIL"],
     ["docs/reports/archive/early-waves/remaining-e01-f1/README.md",
      "docs/reports/archive/early-waves/remaining-e01-f1-raw/README.md"],
     "Macro-expanded definitions are enumerated from an enumeration-only preprocessing and K&R "
     "definitions receive an explicit Unknown row (crates/qcore-c-gateway/src/legacy_enumeration.rs; "
     "tests/e01_source_enumeration.rs; proof/AuditSourceEnumeration.lean).", ["E01-F1-O"]),
    ("C02-P", ["O04", "C02-P"],
     ["docs/reports/archive/early-waves/remaining-c02-p/README.md"],
     "Borrowed pointer-field reads are admitted as contracted-call actuals "
     "(crates/qcore-c-gateway/src/borrowed_actual.rs; tests/borrowed_field_actuals.rs; "
     "proof/QCore/BorrowedActual.lean audited in proof/AuditW4.lean).", ["C02-P-ALIAS-O"]),
    ("O04", ["O04", "O04-ARMS", "O04-TRACE"],
     ["docs/reports/archive/early-waves/remaining-o04/README.md",
      "docs/reports/archive/early-waves/remaining-o04-arms/README.md",
      "docs/reports/archive/early-waves/remaining-o04-trace/README.md"],
     "The per-arm constructor-to-caller cleanup discharge was measured on the real bodies "
     "(crates/qcore-c-gateway/tests/o04_constructor_caller.rs, o04_arms.rs, o04_trace.rs) and "
     "later extended past the four early-return arms.", ["O04-ARMS-O"]),
    ("T03", ["T03", "T03-F", "T03-GUARD-JOIN", "CTP-3"],
     ["docs/reports/remaining-t03/README.md",
      "docs/reports/archive/early-waves/remaining-t03-f/README.md",
      "docs/reports/archive/early-waves/remaining-t03-guard-join/README.md"],
     "source.mutex.guard.v1 lowers onto CheckedMutexInvariantV1 "
     "(crates/qcore-frontend/src/source_mutex.rs; tests/source_mutex.rs, "
     "compiler/tests/checked_mutex_guards.rs); the eleven mutex CT cases are mapped and "
     "proof-bound.", ["T03-GUARD-JOIN-O", "MUTEX-SHARE-CROSS-TASK-BUFFER", "CONF-MUTEX-SYNC-KINDS"]),
    ("P03", ["P03", "P03-F", "PROVIDER-LAUNCH-ISOLATION"],
     ["docs/reports/archive/early-waves/remaining-p03/README.md",
      "docs/reports/archive/early-waves/remaining-p03-f/README.md",
      "docs/reports/provider-launch-isolation/README.md"],
     "linux-confined-v1 enforces filesystem and network confinement "
     "(crates/qcore-verifier-host/src/confinement.rs; tests/confined_process_execution.rs) and a "
     "declared cgroup pids quota bounds one execution (tests/execution_quota.rs).", ["P03-F-O"]),
    ("P01-F2", ["P01-F2"],
     ["docs/reports/archive/early-waves/remaining-p01-f2/README.md"],
     "Installed manifests are bound to the executable's embedded template without executing it "
     "(crates/qcore-verifier-host/src/embedded_template.rs; "
     "tests/package_identity.rs::a_differently_templated_but_valid_package_is_refused_at_spawn).",
     ["P01-F3-O"]),
    ("G03-F1", ["G03-F"],
     ["docs/reports/archive/early-waves/remaining-g03-f/README.md"],
     "PROFILE_MANIFEST_VERSION 2 admits the checkout root (crates/qcore-schemas/src/profile.rs; "
     "crates/qcore-audit/tests/root_source_set.rs; proof/AuditSourceRootAdmission.lean).", []),
    ("G03-F2", ["G03-F"],
     ["docs/reports/archive/early-waves/remaining-g03-f/README.md"],
     "contract/profiles/libevent-core audits Libevent's unmodified CMake database narrowed by a "
     "declared object prefix (crates/qcore-audit/tests/root_source_set.rs).", ["G03-F-O"]),
    ("REASON-CODES", ["REASON-CODES", "GEN-REASON"],
     ["docs/reports/archive/early-waves/remaining-reason-codes/README.md",
      "docs/reports/archive/early-waves/wave9-gen-reason/README.md"],
     "The closed reason vocabulary is a typed field on both carriers and bound into the task "
     "digest (crates/qcore-schemas/src/reason.rs; crates/qcore-schemas/tests/reason_codes.rs; "
     "proof/AuditReasonCategory.lean, proof/AuditReasonCarrier.lean).", []),
    ("T00-CT-SCHEMA", ["T00-CT-SCHEMA", "CTP-1..CTP-8", "PR-*", "PR2-*"],
     ["docs/reports/archive/early-waves/remaining-t00-ct-schema/README.md",
      "docs/reports/ctp-8-ct24-proof/README.md"],
     "The CT manifest and acceptance summary are stage-derived and refused on drift "
     "(compiler/tests/ct_corpus.rs::ct_acceptance_summary_is_derived_from_the_manifest; "
     "scripts/ct_stage_summary.py); T00.3/.4/.5/.9 were done by T00-CT-SCHEMA and T00.7 (proof "
     "stage) by the CT proof-leg cards, now 50/50. T00.1, T00.2, T00.6 and T00.8 were left named "
     "open with no ledger entry and are carried by CONF-CT-SANITIZED-GATING.",
     ["CONF-CT-SANITIZED-GATING"]),
]
before_areas = [entry["area"] for entry in record["open_followups"]]
closed_areas = [area for area, *_ in CLOSED]
for area in closed_areas:
    assert area in before_areas, area
for _, _, paths, _, _ in CLOSED:
    for path in paths:
        assert (ROOT / path).is_file(), path

STILL_OPEN = {
    "unrestricted_c_indirect_access": dict(
        status="narrowed_still_open: typed scalar-field, borrowed field actual, member and chain "
        "admissions landed (C02, C02-P, AG1, CG10 rounds 1-4, W42-W44); on the opt-in current "
        "route 2,154 Unknown rows still carry the indirect-access reason, 222 of them alone "
        "(CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round 4 base)",
        evidence="docs/reports/archive/gateway-and-clang/cg10-indirect-access-sole-residuals-r4/README.md",
        trackers=["CG10-INDIRECT-ACCESS-SOLE-RESIDUALS", "W44-CALL-ARGUMENT-UNCONTRACTED",
                  "W43-INDIRECT-UNTYPED-SINGLE-ACCESS", "CG10-BOUND-ROOT-NULLABLE-OR-TRACKED"],
    ),
    "unrestricted_c_custody_transfers": dict(
        status="narrowed_still_open: the v1 may-alias rule, ALIAS-LOCALS, BORROW-LIVENESS, AG2 and "
        "K4/K5 landed; general relational alias analysis is still absent (corpus unknown_alias "
        "7,440 leaves at the W47 census baseline)",
        evidence="docs/reports/archive/waves-40-47/w47-alias-residuals-census/README.md",
        trackers=["C02-P-ALIAS-O", "W47-ALIAS-FLOW-RESIDUALS", "W47-ALIAS-CALLEE-BORROWED-CLOSURE"],
    ),
}
ledger_ids = {f["id"] for f in matrix["named_followups"]}
new_open = []
for entry in record["open_followups"]:
    if entry["area"] in STILL_OPEN:
        spec = STILL_OPEN[entry["area"]]
        for tracker in spec["trackers"]:
            assert tracker in ledger_ids, tracker
        assert (ROOT / spec["evidence"]).is_file(), spec["evidence"]
        new_open.append({
            "area": entry["area"],
            "status": spec["status"],
            "evidence": spec["evidence"],
            "previous_status": entry["status"],
            "trackers": spec["trackers"],
        })
    else:
        assert entry["area"] in closed_areas, entry["area"]

# The ranked conformance queue's new areas (registered by this card's amendments).
QUEUE = json.loads((ROOT / "docs/reports/conformance-reconciliation/queue.json").read_text())
for item in QUEUE["queue"]:
    if item["area"] in STILL_OPEN:
        continue
    new_open.append({
        "area": item["area"],
        "status": item["title"],
        "evidence": REPORT,
        "rank": item["rank"],
        "rows": item["rows"],
        "trackers": item["trackers"],
    })
for entry in new_open:
    if entry["area"] in STILL_OPEN:
        entry["rank"] = next(i["rank"] for i in QUEUE["queue"] if i["area"] == entry["area"])
new_open.sort(key=lambda entry: entry["rank"])
record["open_followups"] = new_open
record["closed_followups"] = [
    {"area": area, "closed_by": cards, "evidence": paths, "discharge": text,
     "residual_trackers": residuals, "recorded_by": CARD}
    for area, cards, paths, text, residuals in CLOSED
]

# ------------------------------------------------------ run-metadata mirror
record["validation"] = {
    "note": "Run metadata mirrored from acceptance_matrix.json `validation` (the integrator-supplied "
    "landing gate of integrate/fq15 on 2e11d7902) by card CONFORMANCE-RECONCILIATION. Counts of "
    "executed tests, not coverage.",
    "workspace_tests": matrix["validation"]["workspace_tests"],
    "provider_tests": matrix["validation"]["provider_tests"],
    "python_evidence_validator_tests": matrix["validation"]["python_evidence_validator_tests"],
    "lean_audits": matrix["validation"]["lean_audits"],
    "standing_gate": "passed (full landing gate, docs/reports/fq15-integration/integration/gate.json)",
    "full_language_conformance": False,
    "latest_integration_evidence": "docs/reports/fq15-integration/integration/gate.json",
}
record["schema_versions"]["provider_packages"] = matrix["versions"]["provider_packages"]
record["schema_versions"]["provider_packages_note"] = (
    "Mirrored from acceptance_matrix.json versions.provider_packages, which build_matrix.py "
    "derives from providers/*/provider-template.json; the earlier five-package list was stale."
)
record["latest_verified_implementation_revision"] = "2e11d7902"
record["reconciliation_2026_12_17"] = {
    "card": CARD,
    "report": REPORT,
    "base": "f1d65b9b5",
    "full_conformance": False,
    "rows_status_changed": ["R03"],
    "rows_boundary_changed": sorted(ROWS),
    "followups_closed": closed_areas,
    "followups_narrowed": sorted(STILL_OPEN),
    "followups_added": [i["area"] for i in QUEUE["queue"] if i["area"] not in STILL_OPEN],
    "note": "No requirement row is full and full_conformance stays false. A closed follow-up "
    "names its discharging cards and evidence; its residuals stay in named_followups. Projection "
    "coverage is not safety coverage and Unknowns stay in the denominator.",
}

MATRIX.write_text(json.dumps(matrix, indent=1, ensure_ascii=False) + "\n", encoding="utf-8")
RECORD.write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")
print("rows", len(ROWS), "closed", len(CLOSED), "open", len(new_open))
