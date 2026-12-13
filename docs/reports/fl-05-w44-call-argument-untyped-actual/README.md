# FL-05: casts and unevaluated `sizeof` in typed call actuals

Base `56f0bf31b` · Branch `card/fl-05-w44-call-argument-untyped-actual` ·
Follow-up `W44-CALL-ARGUMENT-UNTYPED-ACTUAL` (amended, not retired) ·
Gateway rule [10k](../../agents/rules/10k.md) · Lean
`QCore.TypedActualCastSizeof`

## Increment paragraph

**FL-05 (2026-12-13).** Rule 10k's typed call-actual reader
(`StatementIndex::argument`) now reads two shapes the triage named as the
remainder of `W44-CALL-ARGUMENT-UNTYPED-ACTUAL` after K1's rule 75: an
unevaluated `sizeof` operand (C11 6.5.3.4p2, rule 41's
`QueryOperand::Unevaluated`), which reads nothing, and an explicit
identity-preserving, non-punned object-pointer cast (`ByteView`, `TypedView`,
`Qualifier`; positive pointee; no `volatile` or `_Atomic` on either side),
peeled to its operand, which the existing reader reads with its root premises.
A chain of casts is peeled only when its composed conversion is admitted too,
so a `PunnedView` cannot be laundered through `void *`. The callee's declared
position is still applied by the contract call the statement is re-classified
into: casts at `Consumed` or `Released` positions and at uncontracted callees
stay refused. Lean: 16 audited theorems with shared decision vectors. Three
pinned controls move by design (two `Unknown` to `Safe`, one residual renamed);
no corpus re-measure was run, so the follow-up is amended, not retired.

## What changed

- `crates/qcore-c-gateway/src/typed_actual_cast_sizeof.rs` (new): pure
  decisions `admit_unevaluated_sizeof`, `admit_pointer_cast_actual`,
  `admit_cast_chain`; `cast_pointee` (positive pointee allowlist matching rule
  71a's); `peel_pointer_actual`, which peels parentheses, value-preserving
  implicit casts and admitted explicit casts, and returns the outermost cast
  unpeeled when any link or the composition is refused. Its decision vectors
  are single-sourced (card TA-3) in
  `tests/vectors/typed_actual_cast_sizeof.vectors.json` (7 + 14 + 5 rows).
- `crates/qcore-c-gateway/src/typed_access_positions.rs`:
  `StatementIndex::argument` sets the reader's `unevaluated_queries` and reads
  through `peel_pointer_actual`; `ArgumentPlan` carries the peeled operand's
  tokens (`uncast_operand_tokens`).
- `crates/qcore-c-gateway/src/legacy_call_argument_access.rs`,
  `legacy_storage_duration.rs`: `ArgumentRead.uncast_operand_tokens`, so
  `ArgumentReads.pointer_places` names the peeled operand's place.
- `crates/qcore-c-gateway/src/lib.rs`: module registration.
- `proof/QCore/TypedActualCastSizeof.lean`,
  `proof/AuditTypedActualCastSizeof.lean` (new); generated
  `proof/QCore/Vectors/TypedActualCastSizeofVectors.lean` and the
  `proof/QCore.lean` imports (`scripts/gen_decision_vectors.py`).
- `docs/agents/rules/10k.md` amendment; `docs/agents/gateway.md` regenerated.
- Tests: new `tests/fl_05_typed_actual_cast_sizeof.rs`; re-pins in
  `reader_gaps.rs`, `indirect_access_sole_residuals_r3.rs`,
  `call_argument_access.rs`, `embedded_list_borrowed_container.rs`,
  `small_bundle.rs` (below).
- Verdict locks (user decision 3): the new suite and the four allowlisted
  suites whose pinned verdicts this card flips now carry
  `tests/locks/<suite>.verdicts.lock` (fl_05 42 cases, call_argument_access
  26, reader_gaps 21, indirect_access_sole_residuals_r3 20,
  embedded_list_borrowed_container 15) and leave
  `LEGACY_UNLOCKED_GATEWAY_TESTS` in `scripts/gateway_verdicts.py`.
  `small_bundle`'s move is a diagnostic only (still `Unknown`), so it stays
  allowlisted. A replay recorder added to `tests/support/verdict_lock.rs`
  (`replay_suite`, `record_running_case`) lets each suite's
  `verdict_lock_matches` test call the suite's test functions on its own
  thread and pin every case their central analysis helper reports. The inline
  assertions are kept. A lock written fresh carries no `rule_citation`; the
  moves predate the lock and are recorded below and in the test comments.

This is a behaviour change under `crates/qcore-c-gateway/src` (a precision
admission in rule 10k), not an extraction.

### Review of the earlier session's commit

`16e35de8a` (an earlier headless session, stopped by quota) was reviewed
against the brief and the hard invariants. Kept: the sizeof admission (it
reuses rule 41's existing unevaluated-operand arm) and the single-cast peel.
Fixed in `08da745b4`, `5377bc6a8` and `66162810c`:

1. **Unsound: cast chains.** Each explicit cast was checked alone, so
   `(struct list *)(void *)&c->in` (`ByteView`, then `TypedView`) peeled a
   composed `PunnedView`, which rule 12h refuses. A chain now needs its
   composition admitted (`admit_cast_chain`), and a refused inner link leaves
   the whole chain unpeeled. Before, the outer link was peeled and the inner
   cast handed to the value reader.
2. **Fail-closed tightening: dropped `volatile`.** Only the result pointee's
   qualifiers were checked. A cast that drops `volatile` from its operand now
   refuses too.
3. **Wrong records.** The module, reader comment and rule 10k text said the
   decisions are consulted only at a declared `Borrowed` or data-tail
   position, and listed `PunnedView` among peeled classes. The reader reads
   every actual as a `Borrowed` reading (the decisions are called with
   `ActualPosition::Borrowed`); the declared position is applied by the
   contract call afterwards. The text now says so.
4. **Non-discriminating controls.** The earlier sizeof positives were already
   `Safe` at base (the lexical recogniser decides them). Rows that are
   `Unknown` at base were added (checked by forcing the decisions to
   `Custody`, which restores base behaviour), plus tracked-root negatives.
5. **Unrecorded pin moves.** The earlier session's scoped gate run (its
   `private/gate`, never reported) failed three tests outside the ones it
   re-pinned. Each is a deliberate move of this card, re-pinned below.
6. **Gate rules.** The scoped gate's Python step at `5377bc6a8` refused the
   hand-copied vectors (TA-3) and the missing verdict locks (user decision 3),
   4 failures. Fixed in `66162810c`.

## Theorems (16 audited in `AuditTypedActualCastSizeof.lean`)

- `unevaluated_sizeof_refuses_custody`, `_refuses_evaluated_operand`,
  `_refuses_refused_operand`, `_refuses_non_sizeof`: each refusal fails closed.
- `unevaluated_sizeof_admit_characterization`: admitted iff a
  `Borrowed`/data-tail reading, `sizeof`, and an unevaluated operand.
- `pointer_cast_refuses_custody`, `_refuses_volatile_or_atomic`,
  `_refuses_other_pointee`, `_refuses_non_identity_preserving`: each refusal.
- `pointer_cast_admit_characterization`: admitted iff a `Borrowed`/data-tail
  reading, `ByteView`/`TypedView`/`Qualifier`, no `volatile`/`_Atomic`, and a
  positive pointee.
- `cast_chain_refuses_refused_link`, `cast_chain_refuses_punned_composition`,
  `cast_chain_admit_characterization`: a chain is admitted iff every link and
  the composed conversion are.
- `QCore.Vectors.TypedActualCastSizeofVectors` (generated):
  `unevaluated_sizeof_vectors_hold`, `pointer_cast_vectors_hold`,
  `cast_chain_vectors_hold`: the JSON vectors the Rust test also reads.

Axioms: `propext` or none; no `sorry`, no project axioms.

## Rust binding and controls

The JSON vectors are checked in Rust by `decision_vectors_hold`, the
module's unit test. The
`fl_05_typed_actual_cast_sizeof.rs` controls run the real gateway with fixture
contracts (`d_len`, `d_copy` Borrowed; `d_consume` Consumed; `k_free`
Released; `uncontracted_fn`):

- Positive, `Unknown` at base: `d_copy(t->data, src, sizeof(*t->next) *
  t->cnt)` in a statement and a condition; `return d_copy(…, sizeof(*t->next)
  * t->cnt) != 0`; `return d_len((const char *)t->name) > 0`; `return
  (int)d_len((const char *)t->name) + 1`; `d_len((unsigned char *)t->name)`
  in a statement.
- Positive: byte, qualifier and typed views of members, a member address, a
  decayed array, an interior offset, nested non-punned casts, a chain through
  `void *` to a typed view, a tracked root borrowed through a cast then
  released.
- Negative (not `Safe`): VLA operands; a released root beside `sizeof`;
  uncontracted callees; a cast at a `Consumed` position and at a `Released`
  position; `volatile` and `_Atomic` results; a dropped `volatile`; a union
  pointee; a punned view; a punned chain through `void *`; a refused inner
  link; integer-to-pointer; use after release behind a cast (tracked root,
  member, member of a released root in a return comparison, which reads
  `Unsafe` `UseAfterRelease`); consume then release behind a cast; a borrowed
  root never released (leak).

## Moved pins (all deliberate)

| Test | Row | Before | After | Attribution |
|---|---|---|---|---|
| `reader_gaps.rs` | `return 1 + is_count((const char *)a->name)` | not Safe | Safe | qualifier view read at a Borrowed actual inside a scalar return |
| `indirect_access_sole_residuals_r3.rs` | same row | not Safe | Safe | same |
| `indirect_access_sole_residuals_r3.rs` | `a->a = is_count((const char *)a->name)` | gate kept | Safe | rule 14a's typed member destination now matches |
| `call_argument_access.rs` | `x_alloc(sizeof(*r) * r->count)` then `x_free(p)` | Unknown | Safe | unevaluated `sizeof(*r)`; `r->count` under the never-bound premise |
| `embedded_list_borrowed_container.rs` | `el_count((struct list *)(void *)&c->waiters)` | not Safe | Safe | the chain round-trips to the member's own type (`Qualifier`); a punned `&c->in` row pins the kept refusal |
| `small_bundle.rs` | `return un_peek((unsigned char *)item->valuestring, p)` | Unknown, access refusal | Unknown, uncontracted `un_peek` | the view is read; the uncontracted callee is the residual |

## What stays open

`W44-CALL-ARGUMENT-UNTYPED-ACTUAL` is amended, not retired:

- **No corpus re-measure.** The triage's 5 freed-alone functions (4 cast, 1
  `sizeof`) were not re-measured on the user's `current` run. Its DISCHARGE
  asks for that.
- **`rd_kafka_mock_error_stack_next`** (the one `sizeof(*v)` function) is not
  freed by this slice: its `memmove(errstack->errs, &errstack->errs[1], …)`
  also hands `&errstack->errs[1]`, the element address of a pointer member,
  which stays refused (fixture probe `d_copy(dst, &t->next[1], 4)` is
  `Unknown` at the tip). Registered as
  `W44-CALL-ACTUAL-POINTER-MEMBER-ELEMENT-ADDRESS`.
- **Casts still refused by design:** `PunnedView` and punned chains; casts of
  an offset (`(char *)p->f + n`, rule 14d); `volatile`/`_Atomic`; union or
  opaque typedef pointees; and a cast at a release position
  (`k_free((void *)t->name)` stays `Unknown` while uncast `k_free(t->name)` is
  `Safe`: the release rewrite does not see through the cast).
- The census classes outside the triage's next step (incomplete records,
  unreadable declarations, chains, untyped bases and members, nested calls)
  keep the original text.

## Findings

- `CG10-UNCAST-VIEW-CONST-TYPEDEF-BASE`: the `un_peek` row now reaches the
  uncontracted callee; the contracted whole-call return
  `return rg_peek((unsigned char *)item->valuestring)` is still refused by
  rule 71a's return route. Appended to that follow-up.
- The unevaluated-`sizeof` admission is position independent (a scalar that
  reads nothing), so its `ActualPosition` input is fixed at `Borrowed`.

## Files likely to conflict

`crates/qcore-c-gateway/src/lib.rs` (module list),
`typed_access_positions.rs`, `legacy_call_argument_access.rs`,
`docs/agents/rules/10k.md`, generated `docs/agents/gateway.md`,
`proof/QCore.lean`, `docs/reports/INDEX.md`,
`scripts/gateway_verdicts.py` (allowlist), `tests/support/verdict_lock.rs`.

## Gate

Scoped gate `scripts/gate_scope.py --base 56f0bf31b` at `66162810c` (log
`private/gate-66162810c/`, `gate.json`), run through `private/toolchain/env.sh`:

| Step | Exit | Counts |
|---|---|---|
| submodules | 0 | 1 submodule |
| fmt | 0 | |
| clippy (Linux, all targets) | 0 | |
| lean (`check_lean_audits.py`, whole: a proof root changed) | 0 | 653 audits |
| python (`unittest discover -s scripts/tests`) | 1 | 922 tests, 1 failure (below) |
| rust-suite | 0 | 761 units; 11,086 passed, 0 failed, 25 ignored |
| probes (reevaluation probe, follow-up) | 0, 0 | |

The one Python failure, `test_report_hygiene`'s stale-`INDEX.md` check, came
from this report's directory sitting untracked in the worktree during the run.
The report and the regenerated index were committed in `8198fa46f`, and the
same command re-run there exits 0 (922 tests, OK;
`private/python-rerun.log`). No code changed after `66162810c`.

Other commands: Windows-target Clippy (`cargo clippy -p qcore-c-gateway
--all-targets --target x86_64-pc-windows-msvc --keep-going -- -D warnings`)
exit 0. The LLP64 fixture scan over the changed tests counted 0.
`gateway_verdicts.py check --base 56f0bf31b` is OK (11 locks).
`gen_decision_vectors.py --check` is OK (23 files). `gate_lean.py` for both
modules and the audit exits 0, with 16 theorems at `propext` or no axioms.
`apply_amendments.py --check` exits 0, and `check_report_hygiene.py` passes.
