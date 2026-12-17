# FQ-80: STD-BUFFER-EXTENT-REFUSAL-COST

USER DIRECTION 2026-12-13: launch one card per remaining named follow-up.
Base `892c0d37b`, branch `card/fq-80-std-buffer-extent-refusal-cost`.
Follow-up `STD-BUFFER-EXTENT-REFUSAL-COST` (source
[resource-boundaries-integration](../resource-boundaries-integration/README.md);
triage [FT-1](../ft-1-followup-triage/README.md) row 15, effort S, area
runtime, no `depends_on`).

**Branch point.** The worktree's branch was created at `fa88eb594`, two commits
past the stated base (`bf3bc6e91`, `fa88eb594`: gateway fixes for
Unknown-to-Leak false positives and nonzero scalar-flag correlation). Those
commits are not this card's work and are shared by the FQ-77, FQ-78 and FQ-79
branches. The card's own change is the commits after `fa88eb594`. The scoped
gate ran with `--base 892c0d37b` as briefed, so its plan also covers the two
inherited commits.

## Increment paragraph

**FQ-80 STD-BUFFER-EXTENT-REFUSAL-COST** (2026-12-17; base `892c0d37b`).
An extent outside `1..=MAX_EXTENT` is now refused before any byte storage is
materialised, on the standalone buffer route and on the composed string/buffer
route, at any depth. Before, the value half recorded `ExtentOutOfRange` and
then allocated `vec![0; extent]` anyway, and cloned it again at a record
construction, a field move or a composed borrow. Measured at base,
`bytes(2147483647)` moved through a record took 1.28 s and a composed
whole-extent borrow 1.44 s before the same refusal; at the tip both take about
3 ms. `std_buffer::refused_extents` scans every acquisition once, reading a
`for` body without unrolling it. `check_buffer_program_for_target` runs it after
the custody half and before the value half, and `check_string_program_for_target`
runs it over its embedded buffer statements. The stepper itself now materialises
only admitted extents, so a caller that skips the gate neither allocates nor
panics. `QCore.StdBuffer` gains the gate model `extentGate` with five audited
theorems. The main ones are `a_refused_extent_closes_the_gate` (a refused extent
at any depth closes the gate) and `the_gate_ignores_the_iteration_count`. A
15-row `decision-vectors/1` file binds `admitsExtent` and the nested gate to
Rust. No verdict moves: every program refused at base is refused at the same
code with the same extent message. Two refused programs lose a secondary
diagnostic the value half computed over the refused buffer. The follow-up is
retired; no new follow-up is registered.
([report](../../reports/fq-80-std-buffer-extent-refusal-cost/README.md))

## 1. Check before building

The entry was open at base with the triage's text. The code matched it:
`BufferEvaluation::apply`'s `Acquire` arm pushed `ExtentOutOfRange` and then
inserted `vec![0u8; *extent as usize]`. The resource-helper early guard
(`resource_calls.rs`, `1..=MAX_EXTENT` before graph expansion) covers only the
helper route.

The base measurement is in [probes.json](probes.json): 14 source programs,
each compiled once at base (the fix reverse-applied in the worktree) and once at
the tip. A source literal is an `i32`, so `2147483647` is the largest source
extent (`4294967295` is `Q051`). A constructed `BufferProgram` can carry
`u32::MAX`. What the probes show:

- Every probe is refused at base and at the tip, at the same code.
- Cost appears where the refused bytes are **cloned**: a record construction
  (`rec_max_drop`, 753 ms), a construction plus field move (`rec_max`, 1275 ms),
  and composed borrows (`str_max` 749 ms, `str_max_whole` 1442 ms). A plain
  allocation is cheap at base, because zeroed pages are mapped lazily, so the
  cost is in the clones, not the first allocation.
- A `for 0..0` body is refused by `Q098` before the buffer route, so a dead
  body cannot hide an unchecked extent from source.

## 2. What changed

- `crates/qcore-core/src/std_buffer.rs`
  - `admits_extent(u32) -> bool`: the one statement of `1..=MAX_EXTENT`, read by
    the gate and by the stepper.
  - `refused_extents(&[BufferEvent])` and `refused_extents_at(event, index,
    out)`: every acquisition whose extent is refused, at any depth, as
    `ExtentOutOfRange` attributed to the top-level statement. That is the
    index the value walk already attributes a body's refusals to.
  - `check_buffer_program_for_target`: a new half, after custody and the peak
    measurement and before the value half. A refused extent returns the
    custody and loop-identity errors collected so far plus the extent
    refusals. The value half does not run.
  - `BufferEvaluation::apply`, `Acquire`: a refused extent keeps its name and
    extent (so later statements do not cascade) but gets an empty byte vector.
    `Store` and `FieldStore` write through `get_mut`; loads already read
    through `get`. The lend's `i32::try_from(extent).expect(..)` becomes
    `unwrap_or(i32::MAX)`. For every admitted extent the byte vector has
    exactly `extent` bytes, so each of these is behaviour-preserving there.
- `crates/qcore-core/src/std_string.rs`, `check_string_program_for_target`: the
  same gate over each top-level `StringEvent::Buffer`, after custody and before
  the value half. Each refusal is relayed as `StringError::Composition` with the
  buffer model's message (`Q077`), the mapping the stepper's errors already
  used.
- `proof/QCore/StdBuffer.lean`: `Stmt` (a flat `Event` or a `forLoop` with a
  body), `Stmt.declared` / `declaredAll`, `extentGate`, `gateTopAndLoop` and the
  theorems below. `proof/AuditStdBuffer.lean` prints their axioms and imports
  the generated vectors module. No new audit file.
- `crates/qcore-core/tests/vectors/std_buffer_extent_gate.vectors.json`: tables
  `admits` (6 rows: 0, 1, 4096, 4097, `i32::MAX`, `u32::MAX`) and `gate`
  (9 rows: a top-level and a loop-body acquisition, counts 0 to 4096).
  `proof/QCore/Vectors/StdBufferVectors.lean` is generated from it, and
  `proof/QCore.lean` is regenerated.
- `compiler/tests/std_buffer_extent_gate.rs`: the controls and the vector
  binding (section 4). It uses the shared harness by `#[path]`, as
  `qcore-contract` does, because `qcore-core` has no serde dev-dependency.

Changes under `crates/*/src` are the two above: an earlier refusal of programs
already refused, and stepper hardening that preserves behaviour for every
admitted extent. Nothing under `compiler/src` changes.

## 3. Theorems

All are in `QCore.StdBuffer` and printed in `AuditStdBuffer.lean`. None depends
on `sorry` or a project axiom. They use `propext` and `Quot.sound` only.

| Theorem | Statement |
|---|---|
| `declaredAll_append` | the declared extents of `front ++ back` are those of `front` then those of `back` |
| `a_refused_extent_closes_the_gate` | an extent anywhere in `declaredAll stmts` with `admitsExtent = false` gives `extentGate stmts = false` (fail-closed) |
| `an_open_gate_bounds_every_declared_extent` | an open gate gives `0 < e ∧ e ≤ maxExtent` for every declared `e` (the cost bound) |
| `a_body_extent_is_scanned` | an extent declared in a body is declared by the `forLoop` around it |
| `the_gate_ignores_the_iteration_count` | replacing a loop's count changes nothing about the gate, in any context |
| `gateTopAndLoop_exact` | the vector instance equals `admitsExtent top && admitsExtent nested`, for every count |
| `admits_vectors_hold`, `gate_vectors_hold`, `_count` (generated) | the 6 and 9 vectors agree with the Lean definitions |

Correspondence between `extentGate` and `refused_extents` is maintained by
review and by the vectors, not proved (constraint 28).

## 4. Rust binding and controls

All in `compiler/tests/std_buffer_extent_gate.rs`, 10 tests, all passing:

| Test | Kind | Base | Tip |
|---|---|---|---|
| `a_refused_extent_moved_through_a_record_is_refused_alone` | regression (cost shape) | `Q053` extent, 1.28 s | `Q053` extent |
| `the_value_half_does_not_run_over_a_refused_extent` | ordering | `Q053` extent + `Q053` index 5000 | `Q053` extent only |
| `a_refused_extent_in_a_loop_body_is_refused` | nested | `Q053` extent | `Q053` extent |
| `the_admitted_maximum_still_checks_at_depth` | positive control | admitted, peak 4096 | admitted, peak 4096 |
| `the_composed_route_refuses_before_any_borrow_clones_bytes` | regression, composed | `Q077` extent, 0.75 s / 1.44 s | `Q077` extent |
| `the_composed_route_scans_a_loop_body` | nested, composed | `Q077` `LOOP-WINDOW-BODY-CUSTODY` | `Q077` extent |
| `the_composed_route_still_admits_an_admitted_extent` | positive control | admitted | admitted |
| `the_stepper_materialises_only_admitted_extents` | stepper bound (`u32::MAX`) | 4 GiB zeroed vector; the lend reaches a failing `expect` (by reading) | empty vector, no panic; `MAX_EXTENT` gets exactly 4096 bytes |
| `refused_extents_scans_every_depth_and_attributes_to_the_top_level` | gate unit | (new function) | depth 2 at count 4096, attributed to the top level |
| `std_buffer_extent_gate_vectors_match_lean` | Lean parity | (new) | 6 + 9 rows |

The existing `std_buffer` (52), `composed_window_reach` (13),
`aggregate_owned_field` (22) and `string_concat` (53) targets pass unchanged,
including `a_zero_extent_refuses_and_so_does_one_past_the_maximum`.

The bounded-cost claim is pinned without timing assertions, which would be
load-sensitive on a shared host. The stepper test pins that a refused extent
materialises no bytes. The gate test runs a body of count 4096 that is never
unrolled. `the_gate_ignores_the_iteration_count` states the same in Lean. The
wall times are in `probes.json` as indications only.

## 5. Diagnostic movement (no verdict moves)

No pinned verdict, lock, vector or expected outcome moves. All of these
programs are refused at base and at the tip, at the same code:

- `bytes(4097); b[5000] = 1;`: base `[Q053 extent, Q053 index]`, tip
  `[Q053 extent]`. The index refusal was computed against the refused
  buffer's extent, a second fact about a statement that cannot be modelled.
- `bytes(4097)` moved through a record, then `c[4500] = 1`: the same drop of
  the index refusal.
- Composed route, refused extent inside a `for` body: base `Q077`
  `LOOP-WINDOW-BODY-CUSTODY`, tip `Q077` extent. The value walk that raised the
  body refusal no longer runs for this program.

Custody and loop-identity refusals collected before the gate are kept beside
the extent refusal. The "never returns" and undeclared-effect diagnostics are
not computed for a program refused by the gate.

## 6. What stays open

Nothing of this follow-up. Not changed, and outside scope:
`resource_calls.rs` states `1..=MAX_EXTENT` itself rather than calling
`admits_extent`. Both statements read the same constant, and the helper route
already refuses before expansion. No follow-up is registered for it.

Not applicable: `adversarial_never_safe.json` and `rule_entry_points.rs`
enrol C-gateway never-Safe shapes. This card changes source-route refusal
order and adds no gateway shape. No `docs/agents/rules/<id>.md` describes this
stepper, and STATUS figures do not move (`status_edits` is empty).

## 7. Files likely to conflict

- `crates/qcore-core/src/std_buffer.rs` (a new half in
  `check_buffer_program_for_target`; the `Acquire`, `Store`, `Lend` and
  `FieldStore` arms of `apply`).
- `crates/qcore-core/src/std_string.rs` (import line; one block before the
  evaluation is built).
- `proof/QCore/StdBuffer.lean`, `proof/AuditStdBuffer.lean`, and the generated
  `proof/QCore.lean`.

## 8. Gate

Scoped gate on `ee0a327b0`/`bc763e868`:
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 892c0d37b --out private/gate-card`
(never `--full`). The planner selected its full-workspace plan because the diff
reaches `qcore-core`, and through the inherited commits `qcore-c-gateway`.
Logs are under `private/gate-card/` in the worktree.

| Step | Exit | Count |
|---|---|---|
| submodules | 0 | |
| fmt | 0 | |
| clippy (all targets, `-D warnings`) | 0 | |
| lean (`check_lean_audits.py`) | 0 | 695/695 audits |
| python (`unittest discover -s scripts/tests`) | 0 | 938 tests OK |
| rust-suite | **did not run** | queued 1 h 03 min behind two other rust-suite jobs in the audit queue; the gate was stopped as the brief directs |
| probes (reevaluation) | did not run | after rust-suite |

Card-level runs outside the gate, all exit 0: `cargo test -p qcore-compiler`
for `std_buffer_extent_gate` (10), `std_buffer` (52), `composed_window_reach`
(13), `aggregate_owned_field` (22) and `string_concat` (53);
`cargo clippy -p qcore-core -p qcore-compiler --all-targets -- -D warnings`
on the host and on `--target x86_64-pc-windows-msvc`;
`gate_lean.py --module QCore.StdBuffer --module QCore.Vectors.StdBufferVectors
--audit AuditStdBuffer.lean`; `gen_decision_vectors.py --check` (55 files);
the LLP64 fixture scan (0 found); `apply_amendments.py --check`;
`check_report_hygiene.py`. The rust suite still has to run on the merged tip.
