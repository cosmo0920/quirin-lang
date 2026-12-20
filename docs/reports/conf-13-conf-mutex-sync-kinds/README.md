# CONF-13 / CONF-MUTEX-SYNC-KINDS: every refused synchronization kind keeps its refusal, with a stated ground

Card CONF-13, rank 10 of the conformance queue (row R03). Base `ca5fc96e1`.
The change is a new refusal-ground and source-form table
(`crates/qcore-core/src/mutex_sync_kinds.rs`), one new refused source form in
`source.mutex.guard.v1` (`wait MUTEX with GUARD;`), a new Lean module
(`QCore.MutexSyncKinds`) bound by decision vectors, and the per-kind grounds in
spec §L16.2. No verdict, pin, lock, golden or CT stage moves, and no kind moves
toward `Safe`.

**Increment.** `CONF-MUTEX-SYNC-KINDS` asked that each
`UnsupportedSynchronization` kind be either admitted (source form, checker
rule, Lean theorem, sanitized native run) or kept refused with its soundness
reason in spec §L16, and that deadlock freedom be scoped out or proved. All
nine kinds stay refused at `Q622`. Each now has a recorded ground, returned by
`qcore_core::mutex_sync_kinds::refusal_ground` and bound to
`QCore.MutexSyncKinds.refusalGround` by decision vectors. The grounds are
blocking wait (condition variables), outcome branch (try and timed locks),
shared holders (reader/writer locks and upgradeable guards), re-entrant holder
(recursive acquisition), undeclared order (nested protecting mutexes), rank
not comparable (lock-rank declarations) and capsule authority (completion
capsules). The load-bearing model fact is proved: a `Lock` of a held
generation is refused, never parked (`lock_of_a_held_generation_is_refused`).
The model therefore has no blocking state. It cannot read a wait, a recursive
or shared acquisition, or a deadlock, so deadlock freedom is out of scope, not
proved, with or without ranks. A represented refusal refuses the whole trace
whatever surrounds it (`an_unsupported_construct_refuses_the_whole_trace`). A
condition wait's only checkable reading, release followed by acquisition
under a fresh guard, needs a closed, borrow-free guard
(`a_wait_read_as_release_then_acquire_needs_a_closed_guard`). On the source
side, `wait MUTEX with GUARD;` (a condition-variable wait) now lowers to the
represented `ConditionVariable` refusal at `Q622` instead of a `Q600` grammar
refusal. The unranked nested section and this form both lower through one table
(`SourceRefusalForm`), bound to `formKind`.

## 1. Check before building

The tracker was open at base. `UnsupportedSynchronization` had nine variants
(`mutex_invariant.rs:278`). The checker refused each at `Q622`
(`mutex_invariant.rs:2463`). The Lean model refused `.unsupportedConstruct`
at one step (`unsupported_synchronization_is_refused`), but no theorem covered
a whole trace. Spec §L16.2 listed the kinds as "explicit represented
refusals" with no reason per kind. The only source form reaching `Q622` was the
unranked nested section (`source_mutex.rs`, card `CT33-RANKS`).

The admission option was assessed per kind and not taken. For each kind it
needs a native run the backend cannot produce, or a model shape the profile
does not have:

- A **condition-variable wait** reads soundly as release and then a fresh
  acquisition (proved below). Its native run needs the waiting parent and the
  signalling child interleaved. `mutex_c_emit::classify_trace` renders only
  single-task traces and contiguous child segments, and a wait in either shape
  blocks forever.
- **Try and timed locks** need both outcomes checked. The source lowering
  produces one linear trace and the model has no branch.
- **Reader/writer locks and upgradeable guards** need fractional parked shares
  and several holders per generation. `MutexRecord.holder` is a single
  `Option GuardId`, and parking is all-or-nothing (`holdsFull`).
- **Recursive acquisition** is the refused `Lock` itself (`Q600
  DuplicateLockCapability`, `mutex_invariant.rs:1671`).

The two admission routes that are soundly reachable are registered as
successors (section 7).

## 2. What changed, file by file

- `crates/qcore-core/src/mutex_sync_kinds.rs` (new). `RefusalGround` and
  `refusal_ground(kind)`, total over the nine kinds. `SourceRefusalForm`
  (`UnrankedNestedSection`, `WaitWithGuard`) and its `kind()`, the one place
  the frontend's source-to-kind choice is made. The module doc records why
  C11/POSIX spellings are not source forms.
- `crates/qcore-core/src/lib.rs`: `pub mod mutex_sync_kinds;`.
- `crates/qcore-frontend/src/source_mutex.rs`: the unranked-nesting refusal
  now takes its construct from `SourceRefusalForm::UnrankedNestedSection`,
  which is behaviour-preserving (same variant). `lower_wait` gains the
  5-token shape `wait NAME with NAME;`, which pushes
  `UnsupportedConstruct { ConditionVariable }`. Before this card that shape
  refused at `Q600` ("announcing an acquisition is exactly `wait MUTEX;`").
  `wait NAME;` is unchanged, and every other `wait` shape keeps the `Q600`
  refusal.
- `proof/QCore/MutexSyncKinds.lean` (new), `proof/AuditMutexSyncKinds.lean`
  (new), `proof/QCore/Vectors/MutexSyncKindsVectors.lean` (generated),
  `proof/QCore.lean` (generated).
- `crates/qcore-core/tests/vectors/mutex_sync_kinds.vectors.json` (new): two
  tables, `refusal_ground` (9 rows) and `form_kind` (2 rows), both total over
  their input type.
- Tests: `crates/qcore-core/tests/unit/mutex_sync_kinds.rs`,
  `crates/qcore-frontend/tests/source_mutex_sync_kinds.rs` and
  `compiler/tests/mutex_sync_kinds_vectors.rs` (all new).
- `docs/QCORE_SPEC_r0_3.md` §L16.2 has a new block, "Refused synchronization
  kinds and their grounds". It gives each kind's ground with the theorem that
  backs it, lists the source forms, and states "Deadlock freedom is out of
  scope". The `Q622` entry in the diagnostic table points to that block.
- `docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` G02c: the EBNF gains
  `"wait", NAME, "with", NAME, ";"` (refused at `Q622`), with a side-condition
  bullet.
- `docs/agents/rules/27.md`: a CONF-13 paragraph is appended, amending nothing
  above it. `docs/agents/concurrency.md` is regenerated from it.

No change under `crates/*/src` alters an existing verdict. The only behaviour
change is a diagnostic code on the shape `wait NAME with NAME;`, which no
test, golden or fixture used (`git grep` at base: zero occurrences).

## 3. Theorems (`QCore.MutexSyncKinds`)

| theorem | statement |
|---|---|
| `every_kind_is_refused` | the disposition of every kind is `refused` |
| `every_ground_is_used` | each ground is the ground of some kind (no ground is vacuous) |
| `every_source_form_lowers_to_a_refusal` | each source form lowers to a refused kind |
| `source_forms_are_distinguished` | the two forms lower to different kinds |
| `run_append` | `run` over `pre ++ post` is `run` over `pre`, then `post` |
| `an_unsupported_construct_refuses_the_whole_trace` | `run s (pre ++ unsupportedConstruct t :: post) = none` for every `s`, `pre`, `post`, `t` |
| `lock_of_a_held_generation_is_refused` | if a generation's record has a holder, `step s (.lock t m g) = none`, whatever the task: there is no blocking state |
| `a_wait_read_as_release_then_acquire_needs_a_closed_guard` | if `run s [unlock t g, lock t m g'] = some s'`, then `canRelease s t g` (closed, borrow-free, held by `t`) and `g'` was never minted |
| `refusal_ground_vectors_hold` / `_count`, `form_kind_vectors_hold` / `_count` | generated decision-vector checks (9 and 2 rows) |

`AuditMutexSyncKinds.lean` prints all 12 theorems. The two model theorems use
only `propext` and `Quot.sound`. The rest use no axioms.

## 4. Rust binding and controls

- `compiler/tests/mutex_sync_kinds_vectors.rs` asserts both tables against
  `refusal_ground` and `SourceRefusalForm::kind` row by row, with exhaustive
  counts (9 and 2).
- `qcore-core` unit tests: `every_kind_is_refused_at_q622_by_the_checker` runs
  the unedited checker on each of the nine kinds and asserts a `Q622`
  `UnsupportedSynchronizationConstruct` naming that kind. This is the Rust
  counterpart of the whole-trace theorem. `each_source_form_lowers_to_its_kind`
  checks the form table.
- `qcore-frontend` source tests, 7 tests:
  - Positive control: the section without the wait certifies.
  - `wait m with g;` inside a section lowers to exactly
    `[ConditionVariable]` and refuses `["Q622"]`. The same holds inside a
    child task's own section.
  - The unranked nested section still lowers to `[NestedProtectingMutex]` /
    `["Q622"]` through the table.
  - `wait m;` still lowers to `RegisterWaiter` and certifies.
  - The near misses `wait m with;`, `wait m g;` and `wait m with g g;` keep
    `["Q600"]`.
  - C spellings (`mtx_trylock(m);`, `pthread_mutex_timedlock(m);`,
    `pthread_rwlock_rdlock(m);`, `cnd_signal(m);`) refuse at `["Q013"]`,
    before lowering. This is measured, not assumed.

The existing pins are unchanged: `Q622` golden
`Q622-an-unranked-nested-lock-is-an-unsupported-construct` (message
`UnsupportedSynchronizationConstruct { event: 3, construct:
NestedProtectingMutex }`), CT33's `[Q622, Q622]` unranked control, and
`source_mutex.rs`'s `a_nested_critical_section_is_a_represented_refusal`. All
pass on the tip (`private/t2.log`: `source_mutex` 75 passed, `qcore-core` lib
1147 passed).

**Not added to `adversarial_never_safe.json`**: that corpus and
`rule_entry_points.rs` enrol C-gateway rule shapes. This card adds no gateway
rule and no new never-Safe gateway shape.

## 5. Why the C primitive spellings are not source forms (measured)

A first attempt lowered statements naming `cnd_*`, `pthread_cond_*`,
`mtx_trylock`, `mtx_timedlock`, `pthread_mutex_trylock`/`timedlock` and
`pthread_rwlock_*` to their kinds. The tests showed it unreachable:
elaboration refuses the unresolved callee at `Q013` before the mutex lowering
runs (`["Q013", "Q013"]` for `cnd_wait(c, m);`). Making the spellings reach the
lowering would need them in `is_reserved_source_word`. Constraint 14 requires a
census first, and the census finds them declared as `extern fn` names in the
libc contract corpus (`providers/quirin-provider-libc/contracts/libc/pthread_sync.qv`).
That is the `stream` precedent, so they were rejected and the attempt was
reverted. Those statements stay fail-closed at `Q013`, and a test pins it.
`wait NAME with NAME;` uses only words that are already reserved (`wait`,
`with`), so it needs no census.

## 6. Row edits for the integrator

These cannot be expressed in the amendments schema, and they are not applied.

**R03** (`acceptance.json` `findings[2].remaining_boundary`, and the same
sentence in `acceptance_matrix.json` `requirements[2].remaining_boundary`).
Old:

> Still open: no deadlock freedom (CT33's opt-in rank discipline orders locks and is not a deadlock-freedom proof), condition variables, rwlocks and try/timed locks are refused by this profile (UnsupportedSynchronization), composition with the scoped-task ledger at the model level only

New:

> Out of scope by decision (CONF-13, spec §L16.2): deadlock freedom (the model has no blocking state, QCore.MutexSyncKinds.lock_of_a_held_generation_is_refused; CT33's opt-in rank discipline orders locks and is not a deadlock-freedom proof) and every UnsupportedSynchronization kind, each kept refused at Q622 with a recorded ground (condition variables, including the source form `wait MUTEX with GUARD;`, try/timed locks, rwlocks, upgradeable guards, recursive acquisition, unranked nesting, non-constant ranks, completion capsules). Still open: composition with the scoped-task ledger at the model level only

The `open_followups` entry for `CONF-MUTEX-SYNC-KINDS` (rank 10) retires, and
the tracker leaves `closed_followups[4].residual_trackers`.

## 7. Still open

Both of the following are registered in `integration-amendments.json`. Both
are precision admissions; neither is a soundness gap.

- `MUTEX-CONDVAR-WAIT-ADMISSION`: admit `wait MUTEX with GUARD;` as release
  and then acquisition under a fresh guard. That needs a checker rule, the
  section's guard renamed in the lowering, a mutex C rendering in which the
  parent waits while a child signals (interleaved segments, which
  `classify_trace` refuses today), and a sanitized native run.
- `MUTEX-TRYLOCK-OUTCOME-BRANCH`: admit try and timed acquisition by lowering
  both outcomes into two checked traces. That needs a source form, a checker
  rule for the busy outcome (no effect, no happens-before edge), a Lean
  theorem and a sanitized native run.

Reader/writer locks, upgradeable guards and recursive acquisition get no
successor. Each needs a different model (fractional parking, several holders
per generation, re-entrant phases), and §L16.2 records them as the profile's
boundary.

## 8. Findings

- The spec said the kinds were refused "never silent omissions", but no
  theorem covered a whole trace, only the single step. One now does.
- R03's "no deadlock freedom" was listed as open work. With no blocking state
  in the model it cannot be proved here at all, so it is now a stated scope
  boundary, the reading CT33's own notes already gave.

## 9. Files likely to conflict

`crates/qcore-frontend/src/source_mutex.rs` (the `use` block, the unranked
nesting arm in `lower_statement`, and `lower_wait`), shared with CONF-12.
`crates/qcore-core/src/lib.rs` (one `pub mod` line). `docs/QCORE_SPEC_r0_3.md`
§L16.2 (an inserted block after the CT34 block, and the `Q622` table line).
`docs/QCORE_IMPLEMENTED_GRAMMARS_r0_3.md` G02c (EBNF and side conditions).
`docs/agents/rules/27.md` and the generated `docs/agents/concurrency.md`.
Generated: `proof/QCore.lean`, `docs/reports/INDEX.md`, `docs/reports/README.md`.
The acceptance matrix's Lean audit list gains `AuditMutexSyncKinds.lean`,
which is regenerated at landing.

## 10. Gate

Scoped card gate on `b295476f0` (implementation `c28cc2146` plus this report):
`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base ca5fc96e1
--out private/gate`. It exited 0, and all 8 steps passed. The logs are in the
worktree's `private/gate/`.

| step | exit | counts |
|---|---:|---|
| submodules | 0 | |
| fmt | 0 | |
| clippy | 0 | |
| lean (all: `proof/QCore.lean` changed) | 0 | 708 audits |
| python | 0 | 938 tests |
| rust-suite (25 packages) | 0 | 825 units, 23558 passed, 0 failed, 54 ignored |
| probe-reevaluation_probe, probe-reevaluation_followup | 0 | |

Also run outside the gate:

- Windows-target Clippy (`cargo clippy --target x86_64-pc-windows-msvc -p
  qcore-core -p qcore-frontend -p qcore-compiler --all-targets -- -D
  warnings`): exit 0.
- LLP64 fixture scan over the changed files: 0 counted, 0 found.
- `apply_amendments.py --check`: exit 0.
- `check_report_hygiene.py`: passed.
