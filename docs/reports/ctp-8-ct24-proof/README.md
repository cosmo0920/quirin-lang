# `CTP-8` — CT24 case-bound proof leg (route b)

Base: `48dd16c47` (`main`). Branch: `card/ctp-8-ct24-proof`. Measured implementation commit: `9c1da9ceb`.

## Increment paragraph

**CTP-8** (CT24 case-bound proof leg; [report](../../reports/ctp-8-ct24-proof/README.md)). Binds the last unassessed CT case — **CT24** ("Cleanup destroys an owner before child join", `composed_epoch` route, expected Reject) — on route (b), moving CT case-bound proof from **49/50** to **50/50** (**0** unassessed) and removing the stale "stays withdrawn (constraint 25)" label from `docs/STATUS.md` with zero changes under `crates/*/src` or `compiler/src`. Added `proof/QCore/Ct24CleanupBeforeJoin.lean` and `proof/AuditCt24CleanupBeforeJoin.lean` (10 audited theorems over `QCore.ReadShare`, `QCore.ErrorRegion`, and `QCore.CleanupTaskComposition`), regenerated `proof/QCore.lean`, and added the host-unconditional artifact-bound Rust proof leg `compiler/tests/ct24_proof_leg.rs::ct24_artifact_is_the_lean_proved_cleanup_before_join_refusal` with cross-checked refusal digest `9020470589488188681` in `compiler/tests/proof_leg_digests.rs` (50 Lean digest theorems / 51 Rust constants) and both admitting controls (`after_join.qr`, `independent_owner.qr`) verified distinct. Flipped CT24's `proof` stage to `executed` in `docs/reevaluation/ct_manifest.json`, `compiler/tests/fixtures/ct/CT24/expected.json`, `compiler/tests/ct_corpus.rs`, `scripts/ct_stage_summary.py`, and `docs/reviews/r0_3/acceptance.json`, superseding `docs/reports/ct24-cleanup-task-composition/ct_stage_evidence.json` by declaration without editing it (constraint 21). Scope disclosed as `CTP8-CT24-CLEANUP-REFUSAL-SCOPE`: covers the composed cleanup-release refusal rule on CT24's erased task IR; CT24 stops at `task_ledger_check` before epoch lowering or C emission, and faithful Rust-to-Lean correspondence remains evidence rule 28's review premise.

---

## 1. Probe results

Probed against base `48dd16c47c52a1855c335af96c7b5a2f01d7f6e4` before design:

- **Stale "withdrawn" label:** Waves 26 and 31 withdrew CT24's *mapping* before `CT24-CLEANUP-TASK-COMPOSITION` mapped it on `composed_epoch`. Evidence constraint 25 (`docs/agents/evidence.md`) governs the acceptance-matrix generator's `section_ownership` and says nothing about withdrawn cases. No proof leg had ever been attempted for CT24.
- **Stages CT24's own artifact executes:** `parse`, `elaborate`, `task_lowering`, `task_ledger_check`. In `crates/qcore-verification/src/driver.rs::compile_composed_epoch_source`, `compile_task_source` refuses the erased task half and returns before `lower_composed_epoch`, `check_flat_epoch`, C emission, or native execution.
- **Checked object produced by `compiler/tests/fixtures/ct/CT24/case.qr`:**
  - `qcore_frontend::source_epoch_tasks::read_composed_region(&parsed, "main")` produces `ComposedRegion` with `placement = ComposedRegionPlacement::SpawnSuccessArm`, `duties = [("owner", 1)]`, `remainder = Some(3)`, and one synthesized `erasure.releases` entry (`drop owner;`) inside `region.span`.
  - `split_composed_epoch(&parsed, "main", Some(&region.erasure))` erases `error region R { ... } catch (Failure) quant open R as pack { discharge pack; }` into `drop owner;` at the region's own source position in the `Result::Ok` arm before `join move handle?`.
  - `lower_source_tasks(&task_parsed, &task_typed, "main")` lowers the erased task source to a `TaskModule` whose `main` entry CFG `Ok`-arm performs `TryAllocateBuffer` (`owner`, resource 1), `TrySpawn` with `ScalarOperand::Loan { share: FULL (1024) }` (lending `owner` to child 2), and `DropBuffer` at a `TaskSpan` strictly contained in `region.span` before `Join`.
  - `check_task_module(&task_module)` and `compile_files` refuse that `DropBuffer` with a single `Q600` diagnostic naming `LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2] }` at `error region R`.
- **Existing Lean modules:**
  - `QCore.CleanupTaskComposition` (audited in `AuditRegionJoinsLoan.lean`) composes `QCore.ReadLoan.release` and `QCore.ErrorRegion.discharge` (`executeCleanup`) and proves `cleanup_of_the_lent_owner_before_join_refuses`, `the_same_cleanup_after_join_is_admitted`, and `independent_cleanup_before_join_preserves_the_live_task`, but had no artifact-bound Rust runner.
  - `QCore.ReadShare` models counted read shares (`FULL = 1024`, `MAX_READERS = 2`) and proves `an_outstanding_share_suspends_exclusive_authority`.
- **Binding route:** **(b) a new binding pattern** directly to the composed cleanup/share ledger model (`QCore.Ct24CleanupBeforeJoin` over `QCore.ReadShare`, `QCore.ErrorRegion`, and `QCore.CleanupTaskComposition`), following `CT07-TWO-THREAD-PROOF-LEG`, `CTP-2`, and `CTP-5`. CT24 is refused before emission/execution and produces no F02 trace, so an F02 alphabet extension (route a) does not apply.

---

## 2. What changed, file by file

Zero files changed under `crates/*/src` or `compiler/src`.

| File | Change |
|---|---|
| `proof/QCore/Ct24CleanupBeforeJoin.lean` | New Lean module lifting `CleanupTaskComposition.executeCleanup` onto `QCore.ReadShare` (`FULL = 1024`), proving general refusal while lent, CT24's refusal, `CleanupTaskComposition` agreement, both admitting controls, two-resource independent cleanup, distinct control digests, and pinned `ct24_refusal_digest = 9020470589488188681`. |
| `proof/AuditCt24CleanupBeforeJoin.lean` | New Lean `#print axioms` audit covering all 10 public theorems in `QCore.Ct24CleanupBeforeJoin`. |
| `proof/QCore.lean` | Regenerated via `python3 scripts/gen_lean_roots.py` to export `QCore.Ct24CleanupBeforeJoin`. |
| `compiler/tests/ct24_proof_leg.rs` | New host-unconditional artifact-bound Rust proof leg (`ct24_artifact_is_the_lean_proved_cleanup_before_join_refusal`) and two-resource self-test (`ct24_two_resource_independent_cleanup_preserves_live_loan`). |
| `compiler/tests/proof_leg_digests.rs` | Added `"CT24"` to `CASES_WITH_A_DIGEST_PIN` (all 50 CT cases now cross-checked: 50 Lean digest theorems, 51 Rust constants). |
| `compiler/tests/ct_corpus.rs` | Registered CT24 in `PROOF_GATED_CASES` and `RUNNER_REGISTRY`, and appended `docs/reports/ctp-8-ct24-proof/ct_stage_evidence.json` to `EVIDENCE_FILES` (35 → 36). |
| `docs/reevaluation/ct_manifest.json` | Updated CT24's `proof` stage from `unassessed` to `executed` naming `compiler/tests/ct24_proof_leg.rs::ct24_artifact_is_the_lean_proved_cleanup_before_join_refusal` on `compiler/tests/fixtures/ct/CT24/case.qr`, and updated CT24's `semantic_profile` proof sentence. |
| `compiler/tests/fixtures/ct/CT24/expected.json` | Added `"proof"` to `stages_executed`. |
| `scripts/ct_stage_summary.py` | Appended `docs/reports/ctp-8-ct24-proof/ct_stage_evidence.json` to `EVIDENCE_FILES`. |
| `docs/reviews/r0_3/acceptance.json` | Regenerated via `python3 scripts/ct_stage_summary.py --write` and added `docs/reports/ctp-8-ct24-proof/ct_stage_evidence.json` to `ct_evidence.derived_from` (`proof: 50`). |
| `docs/reports/ctp-8-ct24-proof/ct_stage_evidence.json` | Superseding CT stage-evidence record for CT24 (`supersedes: "docs/reports/ct24-cleanup-task-composition/ct_stage_evidence.json"`), leaving the frozen prior record byte-identical (constraint 21). |
| `docs/reports/ctp-8-ct24-proof/integration-amendments.json` | `quirin-amendments/2` record updating `docs/STATUS.md` (`49/50` → `50/50`, removing "stays withdrawn (constraint 25)", listing CT24's partial scope) and registering `CTP8-CT24-CLEANUP-REFUSAL-SCOPE`. |
| `docs/reports/ctp-8-ct24-proof/README.md` | This report. |
| `docs/reports/ctp-8-ct24-proof/gate.json` | Scoped card gate receipt copied from `private/gate/gate.json`. |
| `docs/reports/INDEX.md` | Regenerated via `python3 scripts/build_docs_index.py`. |

---

## 3. Theorems added (`proof/QCore/Ct24CleanupBeforeJoin.lean`, `proof/AuditCt24CleanupBeforeJoin.lean`)

All 10 theorems are audited in `proof/AuditCt24CleanupBeforeJoin.lean` with only standard Lean axioms (`propext`, `Quot.sound`), zero `sorry`/`admit`, and zero warnings under `-DwarningAsError=true`:

1. `replayFrom_append`: list-concatenation decomposition of `replayFrom`.
2. `cleanupRelease_while_lent_refuses`: whenever `s.custody resource = some (.loaned owner shares)`, `step s (.cleanupRelease owner resource remainder) = none` (via `QCore.ReadShare.an_outstanding_share_suspends_exclusive_authority`).
3. `no_admissible_run_contains_cleanup_before_reclaim`: for any prefix reaching a loaned state and any suffix starting with `cleanupRelease`, `replay` returns `none`.
4. `ct24_refusal_digest`: `mixSteps ct24Steps = 9020470589488188681`.
5. `ct24_cleanup_before_join_is_refused`: `replay ct24Steps = none` (proved via `no_admissible_run_contains_cleanup_before_reclaim`).
6. `ct24_cleanup_task_composition_refuses`: instantiates `QCore.CleanupTaskComposition.cleanup_of_the_lent_owner_before_join_refuses` on CT24's `CleanupTaskComposition.State`.
7. `ct24_after_join_control_is_admitted`: `ct24AfterJoinSteps` replays to `some final` with `cleanupTrace = [1]`, `abandonedCredit = 3`, `capability = .consumed`.
8. `ct24_independent_owner_control_is_admitted`: `ct24IndependentOwnerSteps` replays to `some final` with `cleanupTrace = [1]`, `abandonedCredit = 3`, `capability = .consumed`.
9. `ct24_two_resource_independent_cleanup_preserves_loan`: cleaning independent resource `3` while resource `1` stays loaned to child `2` succeeds and preserves resource `1`'s counted share.
10. `ct24_controls_have_distinct_digests`: neither `ct24AfterJoinSteps` nor `ct24IndependentOwnerSteps` collides with `mixSteps ct24Steps`.

---

## 4. Rust binding, controls, and scope boundary

- **Runner:** `compiler/tests/ct24_proof_leg.rs::ct24_artifact_is_the_lean_proved_cleanup_before_join_refusal` (host-unconditional).
- **Artifact binding:** reads `compiler/tests/fixtures/ct/CT24/case.qr` via `include_str!`, compiles through `compile_files` (asserting the single `Q600 LoanOutstanding { resource: 1, outstanding: 1024, borrowers: [2] }` diagnostic at `error region R`), lowers through `read_composed_region`, `split_composed_epoch`, and `lower_source_tasks`, asserts `check_task_module` refuses with `LoanOutstanding`, verifies the synthesized `DropBuffer` lies inside `region.span` and precedes `Join`, extracts `[Alloc(0, 1), Lend(1, 0, 2, 1024), CleanupRelease(0, 1, 3)]`, checks `mix_steps == CT24_LEAN_REFUSAL_DIGEST` (`9020470589488188681`), and checks the clause-for-clause `replay` transcription admits the prefix (`Some`) and refuses the full sequence (`None`).
- **Controls (never credited as CT24's own proof):**
  - `CT24/after_join.qr` (same loan, join moved before cleanup): compiles cleanly on `ComposedEpochTasksV1`, publishes `released = ["owner"], abandoned_credit = 3`, replays to `Some` with `cleanup_trace = [1], abandoned_credit = 3`, and has a digest distinct from `CT24_LEAN_REFUSAL_DIGEST`.
  - `CT24/independent_owner.qr` (cleanup before join of an unlent owner): compiles cleanly on `ComposedEpochTasksV1`, publishes `released = ["owner"], abandoned_credit = 3`, replays to `Some` with `cleanup_trace = [1], abandoned_credit = 3`, and has a digest distinct from `CT24_LEAN_REFUSAL_DIGEST`.
- **Self-test:** `ct24_two_resource_independent_cleanup_preserves_live_loan` verifies the two-resource independent-cleanup state transition in the Rust transcription.
- **Scope boundary (`CTP8-CT24-CLEANUP-REFUSAL-SCOPE`):** this proof row covers the composed cleanup-release refusal rule on CT24's erased task IR (`QCore.Ct24CleanupBeforeJoin` over `QCore.ReadShare`, `QCore.ErrorRegion`, and `QCore.CleanupTaskComposition`). Because CT24's refused artifact stops at `task_ledger_check` before epoch lowering or C emission, no epoch-bound or native-execution refinement is claimed, and faithful Rust-to-Lean correspondence remains evidence rule 28's review premise.

---

## 5. Findings

- **No Lean-model / Rust-pipeline disagreement found.** `QCore.ReadShare`, `QCore.ErrorRegion`, and `QCore.CleanupTaskComposition` agree with `compile_composed_epoch_source` and `check_task_module` on CT24 and both admitting controls.
- **`proof_leg_digests.rs` theorem naming convention:** any Lean theorem whose name matches `ct<N>...digest` is parsed as a pinned digest equality theorem by `compiler/tests/proof_leg_digests.rs`; non-pin helper theorems about digest distinctness must not end in `digest` (named `ct24_controls_have_distinct_digests`).

---

## 6. Files likely to conflict with parallel cards

- `docs/reevaluation/ct_manifest.json` (only CT24's `semantic_profile` and `proof` stage object touched)
- `compiler/tests/ct_corpus.rs` (`PROOF_GATED_CASES`, `RUNNER_REGISTRY`, `EVIDENCE_FILES`)
- `compiler/tests/proof_leg_digests.rs` (`CASES_WITH_A_DIGEST_PIN`)
- `scripts/ct_stage_summary.py` (`EVIDENCE_FILES`)
- `docs/reviews/r0_3/acceptance.json` (`ct_evidence.derived_from` and regenerated summary)
- `proof/QCore.lean` (regenerated by `scripts/gen_lean_roots.py`)
- `docs/reports/INDEX.md` (regenerated by `scripts/build_docs_index.py`)

---

## 7. Gate table

Measured on implementation commit `9c1da9ceb` (and initial attempt on `cf5744d19`) against base `48dd16c47`:

| Step | Command | Exit | Counts / result | Log / receipt |
|---|---|---|---|---|
| Focused Lean build & audit | `sh .../env.sh python3 scripts/gate_slot.py lean -- python3 scripts/gate_lean.py --module QCore.Ct24CleanupBeforeJoin --audit AuditCt24CleanupBeforeJoin.lean` | `0` | 1 target built, 1 audit passed (10 theorems, standard axioms only) | `private/gate-slot/20261212T054342Z-357530-lean.json` |
| Focused Rust tests | `sh .../env.sh python3 scripts/gate_slot.py rust-suite -- cargo test -p qcore-compiler --test ct24_proof_leg --test proof_leg_digests --test ct_corpus --no-fail-fast` | `0` | 13 passed (2 + 8 + 3), 0 failed | `private/gate-slot/20261212T054743Z-362820-rust-suite.json` |
| Windows-target Clippy | `sh .../env.sh python3 scripts/gate_slot.py build -- cargo clippy --target x86_64-pc-windows-msvc -p qcore-compiler --test ct24_proof_leg --test proof_leg_digests --test ct_corpus -- -D warnings` | `0` | 0 warnings | `private/gate-slot/20261212T054804Z-363480-build.json` |
| Scoped card gate (attempt 1, on `cf5744d19`) | `sh .../env.sh python3 scripts/gate_scope.py --base 48dd16c47 --out private/gate` | `1` | 8/9 passed; `python` had 2 failures (`test_ct_stage_summary.py` stale unsuperseded CT24 pin; `INDEX.md` not yet regenerated), fixed in `9c1da9ceb` | `private/gate/gate.json` |
| Scoped card gate (confirmation, on `9c1da9ceb`) | `sh .../env.sh python3 scripts/gate_scope.py --base 48dd16c47 --out private/gate-2` | `0` | **9/9 steps passed** | `private/gate-2/gate.json` (committed copy: `docs/reports/ctp-8-ct24-proof/gate.json`) |
| — `submodules` | `git submodule status --recursive` | `0` | 1 submodule clean | `private/gate-2/submodules.log` |
| — `fmt` | `cargo fmt --all -- --check` | `0` | clean | `private/gate-2/slots/fmt.json` |
| — `clippy-*` (4 crates) | `cargo clippy -p <pkg> --test ... -- -D warnings` | `0` | 0 warnings across 4 test-reached crates | `private/gate-2/slots/clippy-*.json` |
| — `lean` | `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | `0` | **632** Lean audits passed (including `AuditCt24CleanupBeforeJoin.lean` and `AuditAll.lean`) | `private/gate-2/slots/lean.json` |
| — `python` | `python3 -m unittest discover -s scripts/tests` | `0` | **917** tests passed, 0 skipped | `private/gate-2/python.log` |
| — `rust-suite` (scoped) | `run_test_binaries.py --targets ...` (14 targets) | `0` | **14** units, 14 summaries, **81** passed, 0 failed, 0 ignored | `private/gate-2/rust-suite/summary.json` |
| CT stage summary check | `python3 scripts/ct_stage_summary.py --check` | `0` | `mapped 50 / unmapped 0; depth {'proof': 50}` | stdout |
| Amendments check | `python3 scripts/apply_amendments.py docs/reports/ctp-8-ct24-proof/integration-amendments.json --check` | `0` | valid (`quirin-amendments/2`) | stdout |
| Report hygiene | `python3 scripts/check_report_hygiene.py` | `0` | clean | stdout |
| Docs index | `python3 scripts/build_docs_index.py` | `0` | 10 report index files written | stdout |
