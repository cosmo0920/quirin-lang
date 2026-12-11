# TA-CTP-INTEGRATION: integration decisions for the test-architecture 2–3 and CT proof-leg batch

This page records what the integrator changed while assembling
`integrate/ta-ctp`, beyond merging the cards, and the landing gate.

## Contents

The batch carries test-architecture cards 2 and 3, five CT proof-leg
cards (CTP-1 to CTP-5), and two integration cards that lock main's new
gateway suite. Every card was written by a headless Antigravity
(`agy -p`) session from base `97501e6b8` and ran only its scoped card gate.
The batch was rebased with `--rebase-merges` onto main `9ca6754fe`, then
onto `2ab0307fa`, before the landing gate.

| Card | Change | Verdict movement |
|---|---|---|
| [TA-2](../test-arch-2-verdict-locks/README.md) | verdict locks over five gateway suites (152 locked cases) with a rule-citation check | none (tests only) |
| [TA-3](../test-arch-3-single-source-vectors/README.md) | five single-source decision-vector JSON files; the Lean tables are generated from them (0 diffs on the 66 legacy rows) | none |
| [CTP-1](../ctp-1-task-failure-alphabet/README.md) | route (a): conservative F02 failure-alphabet extension; CT12, CT13, CT16, CT17, CT20 bound | none; `task_trace_relation.rs` relates every extension-free trace exactly as before (`QCore.TaskTraceFailures.extension_free_traces_relate_exactly_as_before`) |
| [CTP-2](../ctp-2-task-refusals/README.md) | route (b): CT02, CT04, CT05, CT18, CT19, CT44, CT47, CT49 bound | none |
| [CTP-3](../ctp-3-mutex-guard/README.md) | route (b): CT26–CT34, CT46, CT48 (`mutex_guard`) bound through the checked mutex event list | none |
| [CTP-4](../ctp-4-sequential-bitfield-atomic/README.md) | route (b): CT06, CT08, CT09, CT11, CT21, CT42 (`sequential`), CT10 (`bitfield_concurrency`) and CT41 (`atomic_publication`) bound | none |
| [CTP-5](../ctp-5-epoch-legacy/README.md) | route (b): CT35, CT36, CT38, CT39 (`epoch`), CT22, CT23, CT25 (`composed_epoch`) and CT40, CT43, CT45 (`legacy_c`) bound; CT24 untouched | none |

The CT case-bound proof count moves from **5/50** to **47/50**. CT14 and
CT15 stay `unassessed` with measured reasons
(`CT14-PROOF-UNASSESSED-NO-REF-ARM`,
`CT15-PROOF-UNASSESSED-NO-JOIN-FAILURE-TRANSITION`); CT24 stays withdrawn
(constraint 25). Rows that cover only part of a scenario say so in their
follow-ups: CT09 (`CT09-PROOF-LAYOUT-UNPROVED`), CT16
(`CT16-PROOF-LOANS-AND-OWNED-ERROR-PAYLOADS-OUTSIDE-PROFILE`), CT44 and
CT47 (`CTP2-CT44-STACK-CAPTURE-BOUNDARY`, `CTP2-CT47-RAW-POINTER-BOUNDARY`),
and CT40, CT43 and CT45 (`CTP5-LEGACY-C-GATEWAY-PREMISE`: the gateway
refusal rule only, never a whole-program proof).

USER DECISIONS 2026-12-11: "Launch TA cards 2 and 3 after landing"; "So,
we need to fill the missing lean proofs"; "Go ahead, launch all seven after
landing"; "Merge the cards and run the full gate when all finish"; "Land
the batch".

## Decisions

- **Shared CT harness lists.** Every CTP card appended to the same lists:
  `PROOF_GATED_CASES`, `RUNNER_REGISTRY` and `EVIDENCE_FILES` in
  `compiler/tests/ct_corpus.rs`, `CASES_WITH_A_DIGEST_PIN` in
  `compiler/tests/proof_leg_digests.rs`, and `EVIDENCE_FILES` in
  `scripts/ct_stage_summary.py`. The merges take the union of the lists.
  `EVIDENCE_FILES` is `[&str; 34]`. `acceptance.json` and
  `ct_evidence.derived_from` were regenerated with `ct_stage_summary.py
  --write --check`.
- **Digest-count assertions.** Each card had pinned the literal number of
  Lean digest theorems and Rust constants. The merged test asserts the
  relation instead: one Lean digest per `CASES_WITH_A_DIGEST_PIN` entry,
  and that count plus one Rust constant.
- **Duplicated header and fixture check.** The CTP-5 merge produced a
  second `const EVIDENCE_FILES` header line, which was removed. CTP-4 and
  CTP-5 both added a `case.c` fixture check to the same function; CTP-5's
  `fixture_name` version was kept, and CTP-4's copy (an unused variable
  under Clippy) was dropped.
- **Supersession test example.** `test_ct_stage_summary.py` used CT41 as
  its example of a case no later record supersedes. CTP-4 supersedes CT41,
  so the example is now CT24, read from
  `ct24-cleanup-task-composition/ct_stage_evidence.json`.
- **Gate read census.** The cards added 22 test units the census had not
  seen, which put coverage below the 90% the census test requires. The 22
  units were recorded and merged (749 of 812 units).
- **`CT-PROOF-F02-CANDIDATES-EXHAUSTED`.** CTP-1 through CTP-5 each retire
  this entry. `apply_amendments.py` refuses to retire an id that is no
  longer registered. CTP-1's file was applied as written. The other four
  were applied from copies without that one entry; the cards' own files
  are unchanged and still give each card's reason for the retirement.
- **Rebase onto `9ca6754fe`.** Main gained one commit while the batch was
  gated. Its only file in common with the batch is the generated
  `proof/QCore.lean`, which was regenerated with `gen_lean_roots.py`. The
  replayed merges took their resolutions from the original merge commits.
  The rebased tip differs from the earlier gated tip `b0ad84377` by exactly
  main's commit.
- **Verdict lock for main's new gateway suite.** The gate on the rebased
  tip failed `gateway_verdicts.py check` and three tests in
  `test_gateway_verdicts.py`: main's
  `declared_member_release_and_registry_nested.rs` arrived after TA-2 made
  a verdict lock mandatory for every gateway integration test (user
  decision 3), and neither side's gate could see the other. Card
  `TA-CTP-LOCK-DMRRN` added a `verdict_lock_matches` test and its lock: the
  suite's five cases, 2 `Safe` and 3 `Unknown`, each the verdict the
  suite's existing tests already assert, over fixtures copied verbatim from
  those tests. The suite was not added to
  `LEGACY_UNLOCKED_GATEWAY_TESTS`.
- **Second rebase, onto `2ab0307fa`.** Main gained four more commits
  after that gate passed, one of which added a test to the same suite. The
  records commit was set aside and the batch was rebased again. That suite
  was the only file merged by hand, keeping both main's new test and the
  lock test; the hand merge dropped one closing brace, which the next card
  restored. Every other file of the rebased tip equals the earlier tip plus
  main's commits.
- **Lock extension.** Card `TA-CTP-LOCK-DMRRN-2` added main's two new
  cases to the lock: `conv` (`Safe`) and `conv_ptr_to_bool` (`Unknown`),
  each as main's test asserts. The five earlier entries are unchanged.
- **Clippy on main.** Main's `1a064bfe7` left a `clippy::collapsible_if` in
  `index_extent/source_observations.rs`, so `cargo clippy --all-targets -D
  warnings` fails on main itself with the pinned toolchain. The integration
  branch moves the nested `if let Some(name)` into the `else if` condition
  as a let chain; a missing name still inserts nothing.

## Landing gate

The full landing gate ran through `private/toolchain/env.sh` as
`scripts/gate_scope.py --base origin/main --full --landing` on `8b97d01ee`
(base `2ab0307fa`). Rust: 756 units, 11,055 passed, 0 failed, 25 ignored.
fmt, Clippy and both reevaluation examples exit 0. Lean exits 0 with 627
audits. The Python suite (901 tests) exits 1 only on
`test_the_derived_facts_are_recomputed_rather_than_carried`, the matrix's
Lean count (627 on disk), which regenerating the matrix from
[the gate record](integration/gate.json) clears. The provider gate was not
selected (no `providers/` change); `provider_tests` 222 is carried from the
test-arch landing gate.

Earlier gates: on the first rebase, the verdict-lock check failed as
described above; on `83a5c1bea` (base `9ca6754fe`) every step passed except
the matrix count, and main then moved again.

After the records commit, which regenerated the matrix from that record, the
Python suite reruns with 901 tests and exits 0.

## For the user

- **Follow-ups.**
  - CT14 and CT15 need production work before they can be bound: a
    reference script for CT14's completed-but-unjoined arm, and a
    join-failure transition for CT15.
  - Test-architecture card 5 (the matrix relation and retirement of the
    inline pins and vector tables) remains.
  - TA-1's replacement case `out-slot-char-store-poisons-frame` still
    needs a sharper input.
  - 45 test units were not recorded under `strace` and remain outside the
    read census.
