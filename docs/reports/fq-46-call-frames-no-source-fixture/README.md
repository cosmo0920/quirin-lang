# FQ-46: CALL-FRAMES-NO-SOURCE-FIXTURE

Card FQ-46 of the rolling follow-up queue (Batch K, triaged by
[FT-1](../ft-1-followup-triage/README.md): effort S, area gateway, no
dependency). Base `24d4db098`, implementation commit `d1c88529d`. Gateway rule
[10b](../../agents/gateway.md#constraint-10b) (its call frame, card
JOINED-PROVENANCE-CALL-FRAMES); no rule text changes and no new rule id. Source
of the follow-up:
[STABILITY-REEVAL-3](../archive/language-and-tooling/stability-reeval-3/README.md).

**Increment.** A C-source fixture suite now ties the construction of rule 10b's
call-frame allow-list to the arm it feeds, end to end through the public
`analyze_unrestricted_c11` route. The new gateway integration suite
`call_frames_c_source` has a verdict lock with 2 cases. In
`plain_01_survives_the_call`, an automatic local `p` that never has its address
taken keeps its joined-provenance relation across an intervening contracted
call (`f_observe(other)`), and the acquisition site settles `Released` at the
exit. In `twin_01_address_escapes_to_file_scope`, the body is the same except
that `&p` is first stored into a file-scope object. The call can then write `p`
through `*saved`, `p` is outside `cfg.conditional_names`, and the site stays
`Mixed`. Both verdicts are `Unknown`, because the lookup's identity refusal
(`UnknownAlias`) stays, as rule 10b requires. A mutation harness applies 6
temporary mutations to a copy of the tree, and all 6 behave exactly as
expected. Two widenings of the allow-list's construction each turn the twin red
with an unsound `Released` settlement: dropping the `frame_protected_locals`
intersection in `legacy_c.rs`, and keeping address-taken names in
`frame_protected_locals`. Restoring the pre-rule blanket forget at a call turns
the plain fixture red. Deleting the call arm's `retain` alone stays green, which
re-measures the vacuity that `CALL-FRAMES-ALLOWLIST-LOCAL-ONLY` records.
Deleting that `retain` together with `outgoing`'s re-application of the same
membership turns the twin red. No analysis code changed, no Lean change was
needed, and no existing verdict, lock or pinned expectation moved. The
follow-up is retired.

**Check before building.** `git log --oneline 24d4db098 --grep
CALL-FRAMES-NO-SOURCE-FIXTURE` shows only `4f6639344` (the STABILITY-REEVAL-3
merge that registered the follow-up). The entry is still in `named_followups`
with the text the triage quotes. At the base the allow-list is built in
`legacy_c.rs` (`cfg.conditional_names = unique.intersection(&parser.frame_protected)
.filter(|name| !parser.formal_parameters.contains(*name))`). The call arm of
`Facts::step` in `legacy_joined_provenance.rs` applies `names.retain(|name|
preserved.contains(name))`, and `outgoing` calls `step` with `preserved =
&cfg.conditional_names` and then re-applies the same membership. The line
numbers in the follow-up are stale. No test in `crates/qcore-c-gateway/tests/`
(top level) drove a local across a contracted call from C source.

**Sibling card.** FQ-42 (`CALL-FRAMES-FRAME-READER-PREMISE`, running in
parallel and not merged here) adds a unit-level mutation suite over the frame
reader's exclusions (`tests/unit/call_frame_reader_premise.rs`, through
`analyze_legacy_c`). This card does not repeat it. This card's fixtures run
through the public `analyze_unrestricted_c11` route under a verdict lock, and
its twin escapes the address to a file-scope object rather than handing a local
copy of `&p` to the call (FQ-42's `ADDRESS_TAKEN`). So a call that is handed
nothing of `p`'s is still shown to be able to write it. Its mutations also
cover the call arm and `outgoing`, which FQ-42's harness does not mutate.

## 1. What changed, file by file

No file under `crates/*/src` or `compiler/src` changed.

- `crates/qcore-c-gateway/tests/call_frames_c_source.rs` (new): three tests
  over synthetic `f_*` contracts (`f_new` nullable owned, `f_observe` one
  borrowed parameter with no result, `f_free` nullable release). These are
  trusted test assumptions, not facts about any library.
  - `a_plain_local_survives_a_contracted_call` asserts four things. The CFG
    holds the contracted call `f_observe`. `p` is in `cfg.conditional_names`.
    The one acquisition site is `Released` at its exit. The verdict and status
    are `Unknown`, with `UnknownAlias { variable: "p" }` retained.
  - `an_address_taken_twin_is_poisoned_by_the_call` asserts that the call is
    imported, that the site is not `Released` (the verdict-bearing check comes
    first and is labelled `UNSOUND SETTLEMENT`), that it is `Mixed`, that `p` is
    not in `cfg.conditional_names`, and that the verdict and status are
    `Unknown`.
  - `verdict_lock_matches` records both cases.
- `crates/qcore-c-gateway/tests/locks/call_frames_c_source.verdicts.lock` (new):
  2 cases, both `Unknown`, written by `gateway_verdicts.py sync --suite
  call_frames_c_source --rule 10b`. Neither case is `Safe`, so
  `rule_citation` is null.
- `docs/reports/fq-46-call-frames-no-source-fixture/scripts/mutations.py`: the
  mutation harness. It copies the tracked and untracked-not-ignored tree into a
  temporary directory, builds with its own target directory, checks that each
  anchor occurs exactly once, and requires each mutation's failing set to equal
  its expected set, including the empty set. A green baseline and a green
  restored copy are both required.
- `docs/reports/fq-46-call-frames-no-source-fixture/logs/mutations.log`: the
  run's output.
- This report, `integration-amendments.json`, and the regenerated
  `docs/reports/INDEX.md`.

A fixture that hands `&p` to the call directly (`f_observe(&p)`) was tried and
dropped. The importer does not lower that call as a `ContractCall`, so no
contracted call would be crossed, and the suite asserts that one is. FQ-42's
`ADDRESS_TAKEN` covers the address handed through a local copy.

## 2. Mutation results

Run by `sh private/toolchain/env.sh python3 scripts/gate_slot.py build --
python3 docs/reports/fq-46-call-frames-no-source-fixture/scripts/mutations.py`
(exit 0). Log: [logs/mutations.log](logs/mutations.log). Every mutation was
applied to a temporary copy, and none is committed.

| Mutation | Expected red | Observed |
|---|---|---|
| frame build widened: `.intersection(&parser.frame_protected)` replaced by `.iter()` | twin | twin red: the site settles `Released` |
| frame reader widened: an address-taken name stays in `frame_protected_locals` | twin | twin red: the site settles `Released` |
| call arm restored to `self.bindings.clear()` (pre-card blanket forget) | plain | plain red: the site is no longer `Released` |
| call arm's `retain` deleted alone | none | green (`outgoing` re-applies the membership) |
| `outgoing`'s membership filter deleted alone | none | green (the call arm alone drops `p` at the call) |
| call arm's `retain` and `outgoing`'s filter both deleted | twin | twin red: the site settles `Released` |

Result: 6 of 6 as expected, with the baseline and restored copies both green.
Under each widening the lock case stays `Unknown`, because the identity refusal
holds. The unsound settlement is in the exit disposition, which the
assertions read and which a later rule could make verdict-bearing.

## 3. Lean

No theorem was added. The card changes no analysis behaviour, and the call
frame's Lean module (`QCore.JoinedProvenanceCallFrames`) already states the
rule this fixture drives. Audit count: 668 Lean audits pass (§5).

## 4. What stays open

Nothing within this follow-up. Deleting the call arm's `retain` alone is still
unobservable through `derive`. That is `CALL-FRAMES-ALLOWLIST-LOCAL-ONLY`,
which stays open and is unchanged. The fourth mutation above re-measures it,
and the sixth shows the arm becomes load-bearing as soon as `outgoing`'s filter
is gone.

## 5. Gates

| Command | Exit | Notes |
|---|---|---|
| `python3 scripts/gateway_verdicts.py check --base 24d4db098` | 0 | 26 locks (25 + this suite) |
| `cargo test -p qcore-c-gateway --test call_frames_c_source` (via `gateway_verdicts.py sync`, `gate_slot.py build`) | 0 | 4 passed (3 tests + the lock helper's self-check) |
| `mutations.py` (via `gate_slot.py build`) | 0 | 6 of 6 as expected |
| `llp64_fixture_scan.py --stdin` over the new test | 0 | 0 counted, 0 found |
| `cargo fmt --all -- --check` | 0 | |
| scoped gate `scripts/gate_scope.py --base 24d4db098 --out private/gate` at `d1c88529d` | 0 | 9 steps passed: submodules, fmt, 5 clippy targets, python (933 tests OK), rust-suite (12 targets, 65 passed, 0 failed) |
| `gate_slot.py lean -- python3 scripts/check_lean_audits.py` | 0 | 668 Lean audits passed (unchanged; no proof edit) |
| `cargo clippy -p qcore-c-gateway --test call_frames_c_source --target x86_64-pc-windows-msvc -- -D warnings` | 0 | Windows-target lint of the new test |

## 6. Findings

- The importer does not lower a contracted call whose actual is `&p` for a
  plain pointer local (`f_observe(&p)` against a `ptr<mut, u8>` borrowed
  parameter) as a `ContractCall`. Nothing is unsound here, because it is
  refused. It is recorded only because it explains the twin's shape.
- Under every widening the verdict stays `Unknown`: the call frame's unsoundness
  is observable only in the exit residual's disposition. The lock alone would
  not catch it, so the suite's assertions read the disposition.

## 7. Files likely to conflict

`docs/reports/INDEX.md` (generated). FQ-42 touches
`legacy_joined_provenance.rs` and `legacy_c.rs`. This card does not, but the
harness's anchors (the call arm's `retain`, `outgoing`'s filter, the
`conditional_names` construction, the address-taken removal loop) are
unchanged by FQ-42's diff, as `git diff 24d4db098
card/fq-42-call-frames-frame-reader-premise` shows.
