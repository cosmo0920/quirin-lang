# `CONF-02`: gated sanitized runs for the CT task route (CONF-CT-SANITIZED-GATING)

Base: `243d6bb1b` (`main`). Branch: `card/conf-02-conf-ct-sanitized-gating`.
Measured implementation commits: `3981360d9`, `6f33a7ebb` (census re-pin). Selection: rank 2 of
[the conformance queue](../conformance-reconciliation/queue.json), row R02.

## Increment paragraph

**CONF-02** (CONF-CT-SANITIZED-GATING, conformance queue rank 2, row R02). The
four task-route native runners in `compiler/tests/ct_corpus.rs` now call
`native_task_run`. It compiles each native observation a second time under
ASan/UBSan (LSan on Linux) and refuses any difference from the ordinary run's
exit status, stdout or stderr. CT01, CT12, CT13, CT14, CT15, CT16, CT20, CT37
and CT50 join `SANITIZED_GATED_CASES`. `SANITIZER_TRANSCRIPT_CASES` is empty, so
the manifest's `recorded_not_gated` count goes from 5 to 0. CT02 gains a
`read_before_move.qr` positive control (T00.1). That control and CT19's
`joined_sibling.qr` (T00.2) are now emitted, run natively against the reference
observation, and run sanitized. Their stages are credited to the control's own
artifact, with `evidence_target: linux`. Fixtures declare `transitive_inputs`,
which the harness recomputes from the quoted-include closure (T00.8). T00.6 is
closed with a reason: the CLI runs are process-level tests, not a compiler pass.
A self-test shows that the agreement check refuses ASan, UBSan and LSan reports.
Gated sanitized-native moves from 10/50 to 21/50 (Linux/macOS; CT50 Linux only).
That is evidence about each case's artifact, not conformance. Nothing changed
under `crates/*/src` or `compiler/src`, no verdict moved, and Lean is unchanged.

## 1. Check before build

At base, the follow-up was still open as the conformance-reconciliation report
describes it:

- `SANITIZED_GATED_CASES` (`ct_corpus.rs:829`) held CT03, CT07, CT09, CT17,
  CT22, CT25, CT26, CT34, CT46 and CT49. `SANITIZER_TRANSCRIPT_CASES` held CT14,
  CT16, CT20, CT37 and CT50, each pointing at a `docs/reports/w6-*` transcript.
- `native_fault_run_defines`, the compile-and-run helper shared by the four
  task-route runners, used `-std=c11 -pthread -Wall -Wextra -Werror` only. No
  runner compiled CT01, CT12, CT13 or CT15 with `-fsanitize`.
- `positive_control` was pinned to CT19 alone
  (`positive_control.is_some() == (id == "CT19")`). The CT19 control stopped at
  task reference execution. CT02 had no control; its "CT01 supplies the control"
  was narrative (T00 finding O5).
- CT14/CT37's `completion_before_join.h` is a one-line `#include` of
  `compiler/tests/fixtures/task_worker_allocations/completion_before_join.h`.
  The inventory check covered only the shim (T00 finding O9).
- `crates/qcorec/tests/cli.rs` still runs CT01 and CT13 end to end
  (`cli_names_owned_profile_and_emits_real_buffer_transfer`,
  `cli_recovery_joins_first_child_after_second_creation_fails`,
  `cli_windows_emission_recovers_from_second_creation_failure`).

This card is harness- and records-only: no source lowering, checker, backend or
Lean change was needed or made.

## 2. What changed, file by file

- `compiler/tests/ct_corpus.rs`
  - `native_task_run` (new) runs on Linux and macOS.
    - It compiles and runs the program plainly, exactly as before.
    - It compiles the same source, header and defines again with
      `TASK_SANITIZER_FLAGS` (`-g -O0 -fno-omit-frame-pointer
      -fsanitize=address,undefined` plus the C11 warning set).
    - The second binary runs with `ASAN_OPTIONS=detect_leaks=1:halt_on_error=1`
      on Linux (`detect_leaks=0` on macOS, where Apple's ASan has no LSan) and
      `UBSAN_OPTIONS=halt_on_error=1:print_stacktrace=1`.
    - It asserts that the two `ExitStatus` values, stdouts and stderrs are
      identical, and returns the plain output, so every existing pinned
      assertion holds for both runs.
    - The flags are harness constants, not fixture data, so no `expected.json`
      edit can drop `-fsanitize`.
    - On Windows it is `windows_c::run`, without sanitizers.
  - `native_fault_run`, `native_fault_run_defines` and `native_join_run` now
    delegate to `native_task_run`. The failed-join run of CT15 has LSan off,
    with the reason in the code: by design it does not reclaim its environment,
    and it leaves through `_Exit(77)`, which never reaches LeakSanitizer's exit
    handler. ASan and UBSan stay on for that run.
  - `derive_stage_plan`:
    - `native_sanitized` for a `deep` runner is now gated on the native gate
      minus Windows (`sanitized_gate`). Every case gated before keeps the gate
      it had, because their `deep_gate` was already `linux`/`macos`.
    - A task-route rejection carrying a `positive_control` has its reference,
      `c_emission` and `native_execution` stages credited to
      `run_positive_control` on the control's own file, on all three hosts, and
      `native_sanitized` on `linux`/`macos`. This follows the CT34-SANITIZED
      precedent of crediting a control's own artifact.
  - `SANITIZED_GATED_CASES` gains CT01, CT02, CT12, CT13, CT14, CT15, CT16,
    CT19, CT20, CT37 and CT50. `SANITIZER_TRANSCRIPT_CASES` is `&[]`. The
    `recorded_not_gated` status stays in the vocabulary.
  - `POSITIVE_CONTROL_CASES` (new) pins `(CT02, read_before_move.qr, 1)` and
    `(CT19, joined_sibling.qr, 2)`. `run_positive_control` now also checks:
    - the emitted C;
    - a native run whose stdout equals `render_task_observation` byte for byte
      and whose stderr is empty;
    - through `native_task_run`, the sanitized rerun.
  - A positive control now implies `evidence_target: linux` (T00 finding O6).
  - `ExpectedCase.transitive_inputs` (new) declares the repository-relative
    files outside the case directory that the case's `.h` and `.c` fixtures
    reach through quoted `#include` directives. `transitive_fixture_inputs`
    recomputes that closure and fails closed: an unresolved include or one that
    leaves the repository panics. The declared set must equal the computed set
    for every mapped case.
  - `RUNNER_REGISTRY` gains `run_positive_control`. `EVIDENCE_FILES` gains this
    card's record (37 to 38).
  - New tests:
    - `native_task_run_refuses_a_sanitizer_report_and_admits_a_clean_run`
      (Linux/macOS) covers four programs. Each fault program runs cleanly when
      compiled plainly: a heap use-after-free, a signed overflow and an
      unreachable allocation. A fourth program is fault-free. Through
      `native_task_run`, the first two must break agreement on Linux and macOS
      and the third on Linux. The fault-free program must agree.
    - `quoted_include_scan_reads_only_quoted_directives` pins the include
      scanner.
- `compiler/tests/fixtures/ct/CT02/read_before_move.qr` (new) is CT02's program
  with the parent's buffer read moved before the move capture, which is
  admitted. It is not byte-identical to CT01, so the fixture-identity disclosure
  is unchanged.
- `expected.json` edits:
  - CT01, CT12, CT13, CT14, CT15, CT16, CT20, CT37 and CT50 add
    `native_sanitized` to `stages_executed`.
  - CT02 and CT19 add four stages and `evidence_target`. CT02 adds its
    `positive_control`.
  - CT14 and CT37 add `transitive_inputs`.
- `docs/reevaluation/ct_manifest.json`: the same rows, edited textually. CT02's
  `semantic_profile` drops its narrative control sentence and names the
  harness-run control.
- `docs/reports/conf-02-conf-ct-sanitized-gating/ct_stage_evidence.json` (new)
  holds the eleven moved cases. Each supersedes its previous holder by
  declaration (constraint 21), and no earlier record is edited.
- `scripts/ct_stage_summary.py`: the `EVIDENCE_FILES` list gains this record.
- `compiler/tests/qr_lexical_selector_census.rs` is re-pinned. The new
  `read_before_move.qr` is one more tracked source whose function header spells
  `spawn` and `join` in its effect row, so both header counts go from 161 to
  162. The census only counts where selector words stand, and no verdict is
  involved. The scoped gate's first run caught it.
- `scripts/tests/test_ct_stage_summary.py`:
  - `test_recorded_transcripts_are_never_counted_as_executed` no longer requires
    a `recorded_not_gated` bucket to exist. It checks the executed and
    recorded counts against the manifest, and pins that no transcript-only case
    remains.
  - `test_a_promoted_status_is_reported_as_drift` stages its fake promotion on
    CT04, a still-unassessed refusal, instead of CT50, which is now really
    executed.
- `docs/reviews/r0_3/acceptance.json`:
  - The generated `ct_evidence` fields are regenerated
    (`ct_stage_summary.py . --write`), and `derived_from` gains this record.
  - R02's `remaining_boundary` and the `ct_evidence.note` counting sentence are
    restated. The note's "10 of 46" and "3 of 46" had been stale since the
    denominator reached 50.
  - CONF-CT-SANITIZED-GATING moves from `open_followups` to `closed_followups`.
  - `apply_amendments.py` cannot express these prose edits, so they are made
    directly, as the reconciliation card did.
- `docs/reviews/r0_3/acceptance_matrix.json`: R02's `observation` note is
  restated. It is a carried section that `build_matrix.py` preserves.
  `named_followups` is untouched; see the amendments.

## 3. Stage movement (manifest)

| Case | Stage(s) | Base | Tip | Runner, artifact, host gate |
|---|---|---|---|---|
| CT14, CT16, CT20, CT37 | native_sanitized | recorded_not_gated | executed | `run_native_task_scenarios`, own `case.qr`, linux/macos |
| CT50 | native_sanitized | recorded_not_gated | executed | `run_native_task_scenarios`, own `case.qr`, **linux** (MAP_FIXED_NOREPLACE) |
| CT01, CT12 | native_sanitized | unassessed | executed | `run_native_owned_transfer`, own `case.qr`, linux/macos (1 and 2 runs) |
| CT13 | native_sanitized | unassessed | executed | `run_native_create_recovery`, own `case.qr`, linux/macos (3 runs) |
| CT15 | native_sanitized | unassessed | executed | `run_native_join_failure`, own `case.qr`, linux/macos (2 runs; failed-join run without LSan) |
| CT02 | task_reference_execution, c_emission, native_execution | not_applicable | executed | `run_positive_control`, `CT02/read_before_move.qr`, all three hosts |
| CT02 | native_sanitized | unassessed | executed | `run_positive_control`, `CT02/read_before_move.qr`, linux/macos |
| CT19 | task_reference_execution, c_emission, native_execution | not_applicable | executed | `run_positive_control`, `CT19/joined_sibling.qr`, all three hosts |
| CT19 | native_sanitized | unassessed | executed | `run_positive_control`, `CT19/joined_sibling.qr`, linux/macos |

Derived summary (`acceptance.json` `ct_evidence`, regenerated):

- `native_sanitized`: executed 10 to 21, `recorded_not_gated` 5 to 0, unassessed
  26 to 20, `not_applicable` 9 (unchanged).
- `task_reference_execution`, `c_emission` and `native_execution` each gain 2
  executed (CT02 and CT19, on the control's artifact).
- Observation counts:
  - `native_sanitized` 32 to 53;
  - `native_execution` 51 to 53;
  - `c_emission` 36 to 38;
  - `task_reference_execution` 29 to 31.
- `case_depth` is unchanged: every case is already at `proof`.

No verdict, diagnostic, trace, pinned digest, proof leg or other case's stage
moved. No case was mapped or unmapped. The numerator moved, and the denominator
did not.

## 4. Per-item disposition

| Item | Disposition |
|---|---|
| CT14, CT16, CT20, CT37, CT50 join `SANITIZED_GATED_CASES` | **Done.** None needed a host reason. CT50's sanitized run is Linux-only for the same reason as its native run. |
| CT01, CT12, CT13, CT15 gain gated sanitized runs | **Done.** |
| T00.1 (CT02 native negative control and harness-checked link) | **Done.** CT02 carries `read_before_move.qr`. The harness checks its acceptance, reference outcome (42, one joined child), emission, native stdout, empty stderr and sanitized agreement, and the inventory pins the file. |
| T00.2 (CT19 native control stage and `evidence_target`) | **Done.** `joined_sibling.qr` is emitted, run natively and run sanitized. The stages are recorded on the control's artifact, and CT19 carries `evidence_target: linux`. |
| T00.6 (CLI end-to-end, CT01/CT13) | **Closed with reason.** `cli.rs` still runs both fixtures as processes. `cli_end_to_end` is not a pass of any route, and putting it in the stage vocabulary would mix a process-level run with compiler passes (T00-CT-SCHEMA's reason, still valid). Both cases' native and sanitized stages are now gated inside `ct_corpus` on their own artifacts. |
| T00.8 (transitively included `completion_before_join.h`) | **Done.** `transitive_inputs` declares the file, and the harness recomputes every case's quoted-include closure (CT03/CT07/CT17's `track.h` resolve inside their case directory). |
| Manifest `recorded_not_gated` reaches 0 | **Done.** |

## 5. Controls

- **Sanitizer agreement.** `native_task_run_refuses_a_sanitizer_report_and_admits_a_clean_run`:
  - use-after-free and signed overflow break agreement on Linux and macOS;
  - the leak breaks agreement on Linux;
  - each fault program runs cleanly when compiled plainly;
  - a fault-free program agrees.
- **Transitive inputs.** Removing CT14's `transitive_inputs` makes
  `ct_manifest_and_fixture_set_agree_and_mapped_cases_execute` fail with
  `CT14: declared transitive_inputs differ ...` (left `{}`, right the adapter).
  The mutation was reverted.
- **Pinning in both directions.** These are unchanged, and now cover the eleven
  new members:
  - `native_sanitized == executed` holds exactly for `SANITIZED_GATED_CASES`;
  - `recorded_not_gated` holds exactly for `SANITIZER_TRANSCRIPT_CASES`;
  - the stage plan is derived from the runner dispatch;
  - `stages_executed` must equal the derived plan.
- **Python mirror.** `scripts/tests/test_ct_stage_summary.py` still shows that a
  promotion (now staged on CT04) is reported as drift.

No new never-Safe shape, gateway rule, decision table or Lean definition, so
there are no adversarial enrolments, decision vectors or theorems. The Lean
audit count is unchanged; see the gate table.

## 6. Boundaries and findings

- **Windows.** The four runners execute natively on Windows through
  `windows_c::run` without sanitizers, so every `native_sanitized` host gate
  omits Windows. This is the same split every earlier sanitized runner has, and
  this card adds no follow-up for it.
- **CT15 failed-join run.** It runs under ASan and UBSan without LSan. Its
  defining property is that the environment is not reclaimed, and it leaves
  through `_Exit(77)`. The successful-join run keeps LSan.
- **Not a data-race check.** The sanitizers are ASan, UBSan and LSan.
  ThreadSanitizer is not used: it does not intercept C11 `thrd_create`, as
  CT03's profile already records. Data-race freedom still rests on the checker.
- **Evidence about one artifact (constraint 23).** A sanitized pass is evidence
  about one artifact under the fixed scripted schedules, not about arbitrary
  schedules or other targets.
- **LLP64 scan.** The C test programs are written without hosted `#include`s
  (`__SIZE_TYPE__` prototypes), so
  `llp64_fixture_scan.py --strict compiler/tests/ct_corpus.rs` reports 0
  counted and 0 found.
- **Sharing by include.** The `CT-FIXTURE-IDENTITY-BYTE-SCOPE` arm (2) is now
  declared through `transitive_inputs`. This is appended as an observation, not
  retired: byte-identity grouping still does not group fixtures by a shared
  transitive input.

## 7. Files likely to conflict

- `compiler/tests/ct_corpus.rs` (`SANITIZED_GATED_CASES`, `EVIDENCE_FILES`,
  `RUNNER_REGISTRY`, `derive_stage_plan`, the native helpers).
- `docs/reevaluation/ct_manifest.json`.
- `docs/reviews/r0_3/acceptance.json` (`ct_evidence`, `open_followups`,
  `closed_followups`, R02).
- `docs/reviews/r0_3/acceptance_matrix.json` (R02 observation note).
- `scripts/ct_stage_summary.py`, `scripts/tests/test_ct_stage_summary.py`.
- Any other CT card that appends to `EVIDENCE_FILES` must reorder after this
  record and regenerate `acceptance.json` (`python3 scripts/ct_stage_summary.py
  . --write`).

## 8. Gate

The gate was the scoped card gate only:
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 243d6bb1b`.
It was never run with `--full` or `--landing`. The plan covered 17 test
targets, Lean none, providers no, and the Python suite always.

Final run, at `6f33a7ebb`, with logs in `private/gate2/`:

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (qcore-audit, qcore-compiler, qcorec, quirin-audit-plugin-measure test targets, `-D warnings`) | 0 each | |
| python (`unittest discover -s scripts/tests`) | 1 | 938 tests, 4 failures, all from the base (below) |
| rust-suite (17 targets) | 0 | 129 passed, 0 failed, 2 ignored |
| gate_scope.py overall | 1 | from the Python step only |

The first run, at `583b8f967` (`private/gate/`), had rust-suite exit 101: 128
passed and 1 failed, `qr_lexical_selector_census`. It was fixed and re-pinned
in `6f33a7ebb`, as recorded above. The Python result was the same 4 failures.

**The four Python failures come from the base, not from this card.** They are:

- `test_contract_corpus.test_libc_functions_are_declared_only_in_the_libc_crate`.
  It lists Win32 names such as `CloseHandle`, `HeapAlloc` and `RegOpenKeyExA`
  that are declared outside the libc crate.
- `test_gateway_verdicts` `test_cli_check_passes`,
  `test_gateway_integration_test_enrollment` and
  `test_g_new_unenrolled_gateway_test_file_refused`. In all three,
  `crates/qcore-c-gateway/tests/win32_llp64_contracts.rs` has no verdict lock
  and is not in `LEGACY_UNLOCKED_GATEWAY_TESTS`.

Base commit `243d6bb1b` ("Add UCRT ABI support, clang-cl syntax compat, and
Win32 libc contracts") introduced every file these tests read. This card changes
none of them: `git diff 243d6bb1b -- crates/qcore-c-gateway providers
scripts/gateway_verdicts.py scripts/tests/test_contract_corpus.py
scripts/tests/test_gateway_verdicts.py` is empty. The fix belongs on main and
is not in this card's scope.

Additional checks:

| Command | Exit | Result |
|---|---|---|
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 702 Lean audits passed (unchanged; no Lean edit) |
| `CARGO_TARGET_DIR=private/win-target cargo clippy -p qcore-compiler --tests --target x86_64-pc-windows-msvc -- -D warnings` | 0 | |
| `cargo test -p qcore-compiler --test ct_corpus` | 0 | 11 passed |
| `python3 scripts/ct_stage_summary.py . --check` | 0 | mapped 50 / unmapped 0 |
| `python3 -m unittest scripts/tests/test_ct_stage_summary.py` | 0 | 54 tests |
| `llp64_fixture_scan.py --strict` on the changed files | 0 | 0 counted, 0 found |
| `apply_amendments.py ... --check` | 0 | valid |
| `check_report_hygiene.py` | 0 | passed |
