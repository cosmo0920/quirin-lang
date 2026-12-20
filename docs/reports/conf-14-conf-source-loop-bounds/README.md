# CONF-14: source loops reach the Exact/AtMost loop-summary vocabulary

Card CONF-14, rank 11 of the r0.3 conformance queue
(`docs/reviews/r0_3/acceptance.json` `open_followups`, tracker
`CONF-SOURCE-LOOP-BOUNDS`, row R06). Base `ca5fc96e1`, branch
`card/conf-14-conf-source-loop-bounds`.

**Increment.** A source program now reaches `LoopBoundEvidence` and
`summarize_general_loop`. On the sequential route (`source.exec12`),
`[| #summarize |]` before `for NAME in 0..BOUND { … }` hands the loop to the
unedited model. The bound decides the evidence; the program never declares it.
A count (a literal or a constant `let`) is `Exact(count)`. A parameter of a
fixed-width integer type, which the checker does not know, is
`AtMost(TYPE::MAX)`. The same body `drop x;` is admitted under `Exact(1)` and
refused under a `u8` parameter bound at `Q200`, by the model's
`NonExactCustody`. That is R06's separation, reached from source.
`QCore.SourceLoopSummary` states the decision and carries R06's theorems over
to the source route, and decision vectors bind it to Rust (Lean audits +1,
`AuditSourceLoopSummary.lean`). No existing verdict, pin, lock, digest,
golden or pinned refusal moves. An unattributed `for` on this route keeps its
`Q500`.

## Check before building

At base the gap was open as stated:

- `summarize_general_loop` and `LoopBoundEvidence` had no caller outside
  `resource_accounting.rs`, its unit tests and `research_extensions.rs`
  (`grep -rn` over `crates` and `compiler`).
- `source.loop.v1` (`crates/qcore-frontend/src/source_loop.rs`,
  `crates/qcore-core/src/source_loop.rs`) unrolls a check-time-constant bound
  and never builds a `Flow` summary.
- On the sequential route, `for` refused at `Q500` ("structured control flow
  is not in the Cycle 12 executable subset"), and a `[| # … |]` clause list
  refused at `Q500` ("statement is not in the Cycle 12 executable subset"),
  both measured with `quirin check` at base.

## Design: which route, and what "not a check-time constant" can mean

On every route that admits a loop today, each value is a check-time constant,
because those routes publish an exact reference observation. The only values
in the language the checker does not know are **function parameters**. The
sequential route checks every function, including `module library;`
definitions and uncalled helpers, and it validates a parameter's annotation
against the §G02t scalar table. A parameter `n: u8` is therefore a real
non-constant bound, and `for i in 0..n` runs `max(0, n) ≤ 255` times. That is
exactly an `AtMost(255)` premise, and it comes from the type rather than from
trust.

`Exact` needs an established count and no early exit (spec §L10, loop-summary
rule 1). A parameter never provides that. So `Exact` comes from a count:

| bound | evidence | identity models | flow model |
|---|---|---|---|
| literal or constant `let`, `1 ..= 4096` | `Exact(count)` | the unrolled body (cleanup lowering, ownership, typed errors, usage) | `summarize_general_loop(body, Exact(count))`, which must equal the unrolled flow |
| parameter `i8 … i64`, `u8 … u64` | `AtMost(TYPE::MAX)` | one representative iteration, after `iteration_is_custody_identity` (`Q099`) | `summarize_general_loop(body, AtMost(max))`; nonzero net is refused (`Q200`) |

The representative iteration is sound for the identity models: the model
admits only a zero-net body, the custody-identity gate requires one iteration
to leave the ownership signature unchanged, and the body has no exit (each
acquisition succeeds and nothing else is admitted). Every count from 0 to the
maximum then leaves the identity models where one iteration leaves them.

A maximum-count loop is **never emitted**. The entry takes no parameter
(`Q020`), and a direct call names a zero-parameter function only (`Q020`).
Both are pinned by `a_maximum_count_loop_is_never_emitted`. An exact loop is
emitted, and its C is byte-identical to its hand-unrolled twin's.

The body admits succeeding acquisitions and `drop` only. Every exit form
(`return`, `break`, `continue`, `raise`, a failing acquisition) and every
other statement (check, call, move, constant, nested block, shadowing
binding) is refused at `Q097`, because an early exit would turn an exact
count into a maximum.

## What changed, file by file

- `crates/qcore-core/src/source_loop_summary.rs` (new): `SummaryBound`
  (`Count`/`Parameter`), `summary_evidence` (the decision: a count yields only
  `Exact`, a parameter only `AtMost`, and nothing yields `Terminating`,
  `Widened` or `Unbounded`), `summarize_source_loop` (the evidence, then the
  unedited `summarize_general_loop`), and `SummaryBoundRefusal`.
  `MAX_EXACT_COUNT` is `source_loop::MAX_ITERATIONS` (4096).
- `crates/qcore-core/tests/unit/source_loop_summary.rs` (new, 6 tests): the
  count and parameter matrices, the same nonzero-net body exact versus
  maximum, zero-net coverage of every count up to the maximum, and overflow
  refusal.
- `crates/qcore-core/src/lib.rs`: `pub mod source_loop_summary;`.
- `crates/qcore-frontend/src/source_loop.rs` (additive): `SUMMARIZE_CLAUSE`
  (contextual, not reserved), `is_summary_attribute`,
  `read_summary_attribute`, `read_summary_header`.
- `crates/qcore-verification/src/driver/loop_summary.rs` (new): the
  sequential route's lowering, `FunctionLowering::lower_summary_loop`. It
  records every operation through the existing `record_acquisition` and
  `record_release`, so a loop body's acquisition is the same acquisition in
  all five models.
- `crates/qcore-verification/src/driver.rs` (+15 lines): `mod loop_summary;`
  and one gate at the head of `lower_sequence`. Only a clause list whose word
  is `summarize` is claimed, so every other statement keeps its bytes.
- `crates/qcore-core/tests/vectors/source_loop_summary.vectors.json` (new): 51
  rows (`count_decision` 8, `parameter_decision` 3, `summary_outcome` 40).
  The generated module is `proof/QCore/Vectors/SourceLoopSummaryVectors.lean`,
  and `proof/QCore.lean` is regenerated.
- `proof/QCore/SourceLoopSummary.lean` (new) and
  `proof/AuditSourceLoopSummary.lean` (new).
- `compiler/tests/source_loop_summary.rs` (new, 17 tests): the Rust side of
  the vectors, plus source-level controls.
- `docs/QCORE_SPEC_r0_3.md`: the profile-table row, the §L10 subsection
  "Source loops that reach the summary vocabulary", and the §L21 `Loop`
  conditions. `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` G02: the
  `summary_loop` production and its side conditions.

## Theorems (`QCore.SourceLoopSummary`, audited, no `sorry`, no axioms beyond `propext`/`Quot.sound`)

- `countDecision_exact_iff`: the count decision is `exact` iff
  `0 < value ≤ 4096`.
- `evidence_count_in_range`, `evidence_count_out_of_range`,
  `evidence_count_some_iff`: a count establishes `exact value.toNat` exactly in
  range.
- `count_never_maximum`: a count never establishes `atMost`.
- `parameter_never_exact`: a parameter never establishes `exact`. An exact
  count is never derived from a bound the checker does not know.
- `source_never_unbounded`.
- `nonInteger_parameter_refused`, `targetWidth_parameter_refused`,
  `count_outside_range_refused`: these cases fail closed.
- `source_exact_retains_net`: an admitted exact source loop has net
  `value * body.net`.
- `source_nonzero_net_maximum_refused`: R06 from source. A parameter-bounded
  loop with a nonzero-net body is refused at every positive maximum. Its proof
  reuses `ResearchExtensions.positive_maximum_nonzero_net_rejected`.
- `source_maximum_has_zero_net`, `source_maximum_covers_every_count`: an
  admitted maximum has zero net, and its total covers every count the loop
  can run.
- `same_body_exact_admitted_maximum_refused`: one nonzero-net body is
  summarized under `exact (n+1)` and refused under `atMost (n+1)`.
- Vectors: `count_decision_vectors_hold`/`_count`,
  `parameter_decision_vectors_hold`/`_count`,
  `summary_outcome_vectors_hold`/`_count` (`by decide`).

`summarizeSource` is `evidence` composed with the unedited
`ResearchExtensions.summarizeBoundedLoop`. The Rust twin composes
`summary_evidence` with the unedited `summarize_general_loop`. The
`summary_outcome` vectors check the second half against the Rust model
directly.

## Controls (`compiler/tests/source_loop_summary.rs`)

| program | base | tip |
|---|---|---|
| `[\| #summarize \|] for i in 0..1 { drop x; }` after `let x = …` | Q500 | admitted. Exact(1); observation and C equal to its unrolled twin |
| same body, `for i in 0..n` with `n: u8` (library) | Q500 | **Q200** (`NonExactCustody`) |
| `for i in 0..n { let y = acquire; drop y; }`, `n: u8` (library) | Q500 | admitted. Function flow equals `summarize_general_loop(body, AtMost(255))`: net 0, peak 1, total 255 |
| same, `n: i8 / u16 / i32 / u64` | Q500 | admitted, totals 127 / 65535 / 2147483647 / `u64::MAX` |
| same body twice per iteration, `n: u64` | Q500 | Q200 (flow overflow) |
| `for i in 0..n { let y = acquire; }` (leak per iteration), `n: u8` | Q500 | Q200 |
| `for i in 0..n { drop x; let y = acquire; }` (zero net, not identity) | Q500 | Q099 |
| `n: bool` / `isize` / `usize` | Q500 | Q098 |
| `for i in 0..2 { drop x; }` | Q500 | Q202 (second release) |
| `for i in 0..2 { let y = acquire; drop y; }` | Q500 | Q099 (`LOOP-SUMMARY-ITERATION-IDENTITY`) |
| count `0` / `-1` / `4097`; `4096` | Q500 | Q098; admitted |
| `return`, `break`, `continue`, check, failing acquire, constant, branch, block in a body | Q500 | Q097 |
| `[\| #summarize, x \|]`, dangling attribute, attribute before a non-`for`, inside an `if` arm | Q500 | Q097 |
| `fn main(n: u8)` with the loop / a call to a parameter helper | Q500 | Q020 |
| unattributed `for` / `[\| #unroll, … \|]` on this route | Q500 | Q500 (unchanged) |
| `[\| #summarize \|]` on `source.buffer.v1` | Q097 | Q097 (unchanged) |

The base column was measured with `quirin check` built at base for two
programs: `[| #summarize |] for i in 0..2 { }` in `main`, which gave `Q500`
"statement is not in the Cycle 12 executable subset" at the attribute, and the
unattributed `for`, which gave `Q500` "structured control flow …". Every other
base cell follows from the same unchanged statement gate. The sequential route
synthesizes every function before its parameter check, so the attribute
refused first in each program.

The core unit tests and the vectors test bind the decision on its own, apart
from any source program.

## Row edits for the integrator (not applied)

`quirin-amendments/2` has no field for requirement rows, so these edits are
listed here. They cover `docs/reviews/r0_3/acceptance_matrix.json`
`requirements` R06, its mirror in acceptance.json `findings`, and
acceptance.json `open_followups`.

- **R06 `support.source.status`**: `absent` → `executed`.
- **R06 `support.source.test_stage`** (new): "cargo test -p qcore-compiler
  --test source_loop_summary; -p qcore-core --lib source_loop_summary::".
- **R06 `support.source.note`**: replace "source.loop.v1 admits constant-bound
  `for` loops by exact unrolling with identity net custody; it does not reach
  the Exact/AtMost summary vocabulary, so this requirement's distinction stays
  unreachable from source. Fail-closed." with "source.loop-summary.v1 (CONF-14,
  sequential route): `[| #summarize |] for NAME in 0..BOUND` lowers to
  LoopBoundEvidence and summarize_general_loop. A count is Exact (the identity
  models check the unrolled body, and the summary must equal the unrolled
  flow). A fixed-width integer parameter is AtMost(TYPE::MAX) (identity body,
  one representative iteration, never emitted). The same nonzero-net body is
  admitted under Exact(1) and refused at Q200 under a parameter bound."
- **R06 `support.mechanized.test_stage`**: append "; proof/AuditSourceLoopSummary.lean
  (QCore.SourceLoopSummary, decision vectors source_loop_summary.vectors.json)".
- **R06 `entry_points`**: add
  `crates/qcore-core/src/source_loop_summary.rs::{summary_evidence,summarize_source_loop}`
  and
  `crates/qcore-verification/src/driver/loop_summary.rs::FunctionLowering::lower_summary_loop`.
- **R06 `remaining_boundary`**: replace "…and never reaches LoopBoundEvidence
  or summarize_general_loop, so no source program reaches this requirement's
  Exact/AtMost vocabulary." with "…; source.loop-summary.v1 (CONF-14) reaches
  the vocabulary on the sequential route: a count is Exact and a fixed-width
  integer parameter is AtMost(TYPE::MAX), with nonzero-net maxima refused at
  Q200. An exact body that acquires runs at most once
  (LOOP-SUMMARY-ITERATION-IDENTITY); maximum-count loops are checked but never
  emitted (LOOP-SUMMARY-EMISSION); isize/usize parameter bounds
  (LOOP-SUMMARY-TARGET-WIDTH) and loops in branch arms (LOOP-SUMMARY-IN-ARM)
  are refused." Keep the existing sentences on `while`, task scopes and
  identity alternatives.
- **acceptance.json `open_followups`**: remove `CONF-SOURCE-LOOP-BOUNDS` (rank
  11), and add a `closed_followups` entry with `closed_by` `["CONF-14"]`.

R06's status word can stay `repaired_model`. The integrator decides whether
an executed source cell, with the boundary above, moves it.

## What stays open (new follow-ups, registered)

- `LOOP-SUMMARY-ITERATION-IDENTITY`: an exact summarized body that acquires
  runs at most once (Q099). The sequential route's resource identities are
  literals, and `LoweringProgram` requires each one to be acquired at most once
  per function. Per-iteration identities need a fresh-identity scheme in the
  cleanup lowering, the reference interpreter and the C trace.
- `LOOP-SUMMARY-EMISSION`: a maximum-count loop is checked and never emitted.
  Emitting one needs an argument-passing call (or a runtime-valued source)
  that reaches a parameter, a real C loop in `emit_c11`, and a native
  observation over a range of counts.
- `LOOP-SUMMARY-TARGET-WIDTH`: `isize`/`usize` parameter bounds are refused,
  because the sequential lowering does not receive the recorded target.
- `LOOP-SUMMARY-IN-ARM`: a summarized loop inside a branch arm is refused.

## Findings

- The adversarial never-Safe corpus
  (`crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`) and
  `tests/support/rule_entry_points.rs` belong to the C gateway's verdicts.
  This card adds a source-language construct and no gateway verdict shape, so
  nothing was enrolled there.
- `summarize_general_loop` short-circuits `AtMost(0)` for any body (V05's
  observation). No source bound reaches `AtMost(0)`, because every
  fixed-width maximum is positive. The vectors pin the model's behaviour at
  count 0 anyway.

## Files likely to conflict

- `crates/qcore-verification/src/driver.rs`: one `mod` line and the head of
  `FunctionLowering::lower_sequence`.
- `crates/qcore-frontend/src/source_loop.rs` (appended section) and
  `crates/qcore-core/src/lib.rs` (one `pub mod` line).
- `docs/QCORE_SPEC_r0_3.md` (profile table, §L10, §L21 `Loop`) and
  `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` (G02).
- Generated: `proof/QCore.lean`, `docs/reports/INDEX.md`.

## Gate

The scoped card gate ran on the implementation commit `4823e90ba`:
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base ca5fc96e1
--out private/gate`. The run was not `--full`, and it exited 0 with 8 steps
passed. Logs are under the worktree's `private/gate/`.

| step | exit | counts |
|---|---|---|
| submodules | 0 | 1 submodule, libevent at `d82464a27` |
| fmt (`cargo fmt --all -- --check`) | 0 | |
| clippy (`cargo clippy --all-targets -- -D warnings`) | 0 | |
| lean (`check_lean_audits.py`, whole proof, because a root changed) | 0 | 708 audits passed |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests, OK |
| rust-suite (`run_test_binaries.py`, 25 packages) | 0 | 824 units, 11792 passed, 0 failed, 27 ignored, 152 filtered |
| probe `reevaluation_probe` / `reevaluation_followup` | 0 / 0 | |
| Windows-target clippy (`--target x86_64-pc-windows-msvc`, the four changed crates, `--all-targets -D warnings`) | 0 | |
| LLP64 fixture scan (`--stdin` over the changed files) | 0 | 0 counted, 0 found |
| `apply_amendments.py … --check` | 0 | |
| `check_report_hygiene.py`, `gen_decision_vectors.py --check` | 0, 0 | 68 vector files |
