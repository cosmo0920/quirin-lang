# SOURCE-REVIEW-FOR-INCREMENT-ORDER: the source review reads a loop in first-pass order

Card SOURCE-REVIEW-FOR-INCREMENT-ORDER, follow-up of the same id, registered
by SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS (branch
`card/source-review-status-witness`, rule 11rb, not on main when this card
started). Base `06e2c6c07`, the tip of that branch. Gateway rule **11rc**,
Lean module `QCore.SourceReviewForIncrementOrder`.

## Increment

**SOURCE-REVIEW-FOR-INCREMENT-ORDER (gateway rule 11rc).** The source
review's must-initialize walk read a `for` statement's children in AST order:
initializer, condition variable, condition, increment, body. So a write in
the increment counted before the body's first pass, and `int x; for (i = 0;
i < n; x = 1) { use(x); i++; }` was `Safe` on the review row although the
first pass reads `x` uninitialised. Now the walk reads a `for` in first-pass
order: initializer, rule 11rb's loop-entry drop, condition, body, increment.
The body is read from the state at the condition test joined with the state
after the increment, so the increment's guard and status invalidations still
reach later passes. A `continue` now carries its state to a `for`'s increment
and to a `do`'s condition, where the walk used to drop it. That closes `do {
if (c) continue; x = 1; } while (…); use(x);`, which was also `Safe`. A `for`
now exits from the state at its condition test, not from the state before its
initializer. The rule only narrows and moves no custody verdict. In the locked
suite, 7 of 12 controls move from `Safe` to `Unknown`, and all 7 honest shapes
stay `Safe`. The Fluent Bit measurement is in §6.

## 1. Check before building

The follow-up is not in the base matrix's `named_followups`. The parent card
registered it in
`docs/reports/source-review-status-witness/integration-amendments.json`. It
is live at the base. The generic `("ForStmt" | "WhileStmt" | "DoStmt" |
"SwitchStmt", _)` arm in `index_extent/source_observations.rs` walked
`children[1..]` (condition variable, condition, increment, body) in order.
`ContinueStmt` set `returned` and dropped the state. Under the base walk, the
locked suite's `increment_write_body_use`, `increment_comma_write`,
`nested_increment_write`, `increment_records_status`,
`for_exit_after_condition_rewrite`, `do_continue_skips_write` and
`do_continue_in_switch_skips_write` are all `Safe` (§4).

## 2. The walk order and the other loop arms

**`for (init; cond; inc) body`** (new `ForStmt` arm, five children as Clang
emits them, an absent part an empty child):

1. `before` = the incoming state; walk `init`.
2. Rule 11rb's `drop_loop_written_statuses` over the condition variable,
   condition, increment and body (unchanged placement: after the
   initializer, before the condition).
3. Walk the condition variable and the condition. `entry` = this state, the
   state at the first condition test.
4. Save the enclosing loop's `break` and `continue` states (`enter_loop`).
5. Walk `inc` from a copy of `entry` and join the result into the state. The
   join keeps `entry`'s missing set, since the increment's writes reach no
   first pass. It keeps every status and guard the increment invalidates
   invalidated, because a later pass runs the increment before the body. This
   reading also makes every observation the previous order made in the
   increment.
6. Walk `body`.
7. `leave_loop`: join every `continue` state into the state
   (`rejoins_pass(For, Continue)`), keep the `break` states apart (a `break`
   skips the increment), and restore the enclosing loop's.
8. Walk `inc` again, from the body's end joined with the `continue` states.
9. Join `entry` (an exit at the first condition test) and `before` (so the
   post-loop state is never stronger than the previous walk's), then the
   `break` states.

A `ForStmt` without five children gets a `SourceReviewUnavailable`
observation, so the function's row is `Unknown`. It is then walked as before.

**`continue`.** `ContinueStmt` joins its state into `Review.continue_exit`
before it sets `returned`. Every loop arm saves and restores the enclosing
loop's `break_exit` and `continue_exit` (`enter_loop` and `leave_loop`). The
`switch` arms leave `continue_exit` alone, because a `continue` inside a
`switch` targets the enclosing loop.

**Audit of the other loop arms:**

- **`WhileStmt [condition, body]`.** The order is right: drop, condition,
  `incoming`, the true edge, body. A `continue` reaches the condition and so
  the exit. The base dropped `continue` states, but the exit state already
  joins `incoming`, which a `continue` state can only narrow further. The arm
  now joins them, which only narrows; no locked row moves. The same holds for
  the generic `WhileStmt`/`DoStmt` fallback (a `while` with a condition
  variable).
- **`DoStmt [body, condition]`.** **Same class of mistake, fixed.** A
  `continue` in a `do` body jumps to the condition, and the loop can exit
  there. The base dropped its state. Since the `do` exit does not join the
  incoming state (the body runs at least once), `do { if (c) continue; x = 1;
  } while (…); use(x);` was `Safe`. The arm now joins the `continue` states
  before the condition (controls `do_continue_skips_write`,
  `do_continue_in_switch_skips_write`: `Safe` → `Unknown`).
- **`for` exit.** **Same class of mistake, fixed.** The generic arm captured
  `incoming` before the initializer and the condition. When the body never
  falls through, the exit state was exactly that `incoming`, holding a status
  that the condition rewrote: `r = f(&l); for (; (r = g()) != 0;) { return; }
  if (r == 0) use(l);` was `Safe` (control
  `for_exit_after_condition_rewrite`: `Safe` → `Unknown`).
- **A guard that the loop body rewrites.** This is not an ordering mistake. A
  later pass of any loop can test a guard that the body itself mutated, and
  the walk reads the body once. SOURCE-REVIEW-GUARD-WITNESS-ALIAS (registered
  by the parent) already names "drop guards whose base a loop may write on
  loop entry", so this card registers nothing new for it.

## 3. What changed

| File | Change |
| --- | --- |
| `crates/qcore-c-gateway/src/loop_walk_order.rs` (new) | `LoopKind`, `PassEnd`, `Next`, `next_part`, `rejoins_pass`; vector binding and unit tests. |
| `crates/qcore-c-gateway/src/lib.rs` | `pub mod loop_walk_order`. |
| `crates/qcore-c-gateway/src/index_extent/source_observations.rs` | New `ForStmt` arm (§2) and fail-closed shape arm; `Review.continue_exit`, `SavedExits`, `enter_loop`, `leave_loop`; the `ContinueStmt`, `WhileStmt`, `DoStmt` arms; the generic arm split into a loop fallback and a `switch` arm. |
| `crates/qcore-c-gateway/tests/source_review_for_increment_order.rs`, `tests/locks/source_review_for_increment_order.verdicts.lock` | Locked suite: 7 honest shapes, 12 controls (§4). |
| `crates/qcore-c-gateway/tests/vectors/loop_walk_order.vectors.json`, `proof/QCore/Vectors/SourceReviewForIncrementOrderVectors.lean` (generated) | 24 rows: the whole input space of `next_part` and of `rejoins_pass`. |
| `proof/QCore/SourceReviewForIncrementOrder.lean`, `proof/AuditSourceReviewForIncrementOrder.lean` | Model and audit (§5). |
| `docs/agents/rules/11rc.md`, generated `docs/agents/gateway.md`, `docs/agents/README.md` | Rule 11rc. |
| `tests/fixtures/adversarial_never_safe.json`, `tests/support/rule_entry_points.rs` | Rule 11rc enrolled: `relational-for-increment-rewritten-status`, `relational-for-exit-condition-rewritten-status` (custody stays non-`Safe`). |
| `proof/QCore.lean` | Regenerated root. |

No contract, provider, digest or other suite's lock changes. The parent's
`source_review_status_witness` lock still matches. Its
`for_increment_rewrites_witness` control stays `Unknown`, now through rule
11rb's drop instead of the AST order.

## 4. Controls (locked suite)

Each row is the source review's row for `subject`: `Safe` with no
observation, otherwise `Unknown` with every message pinned. The "Base walk"
column was measured by emitting the suite with `source_observations.rs` at
`06e2c6c07` swapped in, then restoring the card's bytes and checking the round
trip (`private/measure/base-walk-emit2.json`).

| Case | Base walk | Card |
| --- | --- | --- |
| honest `initializer_write` | Safe | Safe |
| honest `condition_write` | Safe | Safe |
| honest `body_write_then_use` (a write earlier in the same pass) | Safe | Safe |
| honest `write_before_loop_increment_use` | Safe | Safe |
| honest `continue_after_body_write` | Safe | Safe |
| honest `do_continue_after_write` | Safe | Safe |
| honest `status_inside_for_body` (11rb status with `continue`) | Safe | Safe |
| control `increment_write_body_use` (the finding) | **Safe** | Unknown |
| control `increment_comma_write` (`i++, x = 1`) | **Safe** | Unknown |
| control `nested_increment_write` | **Safe** | Unknown |
| control `increment_records_status` (`r = 0` before, `r = f(&l)` in the increment) | **Safe** | Unknown |
| control `for_exit_after_condition_rewrite` | **Safe** | Unknown |
| control `do_continue_skips_write` | **Safe** | Unknown |
| control `do_continue_in_switch_skips_write` | **Safe** | Unknown |
| control `for_continue_before_write_increment_use` | Unknown | Unknown |
| control `for_break_skips_increment_write` | Unknown | Unknown |
| control `increment_call_invalidates_guard` (`mutate(c)` in the increment) | Unknown | Unknown |
| control `for_increment_rewrites_witness` | Unknown | Unknown |
| control `while_continue_rewrites_witness` | Unknown | Unknown |

`increment_call_invalidates_guard` locks the case that a plain reorder would
have opened. The first cut of this card read the body from `entry` alone, so
the guard `c->limit` reached a later pass after `mutate(c)` ran. §2 step 5
closes it, and the base walk had it closed only by accident of order.

## 5. Theorems (`QCore.SourceReviewForIncrementOrder`)

The model is straight-line: `write v`, `use v`, and `skipRest`, a `continue`
that the pass may take there. The walk's state is the set of
definitely-written variables, and a join intersects them.

- `admittedUses_sound`: a use the walk admits from a state vouched for by
  `pre` was written in the statements a pass ran before it.
- `body_use_dominated`: in first-pass order (`bodyUses .firstPass`), a body
  use is admitted only if a write in the initializer, the condition or the
  body before it dominates it.
- `condition_order_admits_undominated` (necessity): the previous order admits
  the probe `for (; ; x = 1) use(x);` with nothing written before the use.
  `first_pass_refuses_probe` shows the card's order refuses it.
- `body_entry_join_after_increment`: joining the entry state with the state
  after the increment leaves the entry's written set; this is the Rust step 5.
- `walkEnd_sound`: the fall-through joined with every `continue` is written
  on every way a pass can end (`passes`).
- `increment_use_dominated`: an increment use is admitted only if every first
  pass that reaches the increment wrote the variable before it.
- `do_exit_sound`; `do_without_continue_join_misreads` (necessity: without the
  join, `do { if (c) continue; x = 1; } while (…)` admits `x`);
  `do_with_continue_join_refuses`.
- Routing: `continue_reaches_increment`, `break_skips_increment`,
  `continue_reaches_do_condition`, `break_never_rejoins`,
  `leave_never_rejoins`, `continue_always_rejoins`.
- Helpers: `writes_append`. Non-vacuity: `honest_body_write_is_admitted`.
- Generated: `next_part_vectors_hold` and `rejoins_pass_vectors_hold` (12
  rows each). They are bound to Rust by
  `loop_walk_order::tests::decision_vectors_hold`, and the walk's
  `leave_loop` calls `rejoins_pass`.

That is 18 theorems plus 2 generated vector theorems. Each depends only on
`propext` and `Quot.sound`, or on no axiom (§7). Faithful Clang
extraction of the five `for` parts and of each `continue`'s target loop is a
premise (trust boundary 28). The model covers the missing set. The
relational facts (statuses and guards) are carried by rule 11rb's model and by
the locked controls.

## 6. Measured verdict movement

Pending: the unit-level measurement at Fluent Bit `26af7778b` follows in a
records-only commit.

## 7. Gates

Pending: the scoped card gate on this commit.

## 8. What stays open and findings

- **SOURCE-REVIEW-FOR-INCREMENT-PRECISION (registered).** To keep the card
  narrowing-only, two imprecisions stay. The increment's first reading from
  `entry` keeps the previous order's observations: `for (;; use(x)) { x = 1;
  }` stays `Unknown`, although every path to the increment writes `x`. The
  post-loop state still joins the state before the initializer: `for (x = 0;
  c; ) {} use(x);` stays `Unknown`. Dropping either one is a precision gain
  (`Unknown` → `Safe`). It needs its own proof and measurement.
- The body-rewritten-guard shape (§2) belongs to
  SOURCE-REVIEW-GUARD-WITNESS-ALIAS.
- The parent registered this follow-up on its own branch. If
  SOURCE-REVIEW-RELATIONAL-STATUS-WITNESS lands first, its `register` of this
  id precedes this card's. In that case, drop this card's `register` entry
  and keep the `retire`.

## 9. Files likely to conflict

`crates/qcore-c-gateway/src/index_extent/source_observations.rs` (loop arms;
the sibling OUT-PARAM-ON-RETURN-INIT also edits them),
`crates/qcore-c-gateway/src/lib.rs`, `tests/fixtures/adversarial_never_safe.json`
and `tests/support/rule_entry_points.rs` (additive), and the generated
`docs/agents/gateway.md`, `docs/agents/README.md`, `proof/QCore.lean` and
`docs/reports/INDEX.md`.
