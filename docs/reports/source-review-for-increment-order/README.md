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
stay `Safe`. Measured at Fluent Bit `26af7778b`, a Clang-AST pre-filter over 723
production units picked 44 that hold a `for` increment write, a `do`
`continue` or a `for` body ending in `return` or `goto`. Over those 44 units,
3 review rows move from `Safe` to `Unknown`. Each is a `mk_event_foreach` loop
whose `event` the first pass reads before the increment writes it, guarded
only by a correlation the review cannot prove. No custody verdict moves.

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

**Units.** The universe is the 723 production units of the profile
libraries at `26af7778b`: `fluent_bit` (`src/`, `plugins/`) 525, `librdkafka`
94, `monkey-libevent` 38, `cmetrics` 34, `ctraces` 17 and `chunkio` 15.
Tests, examples, benchmarks and `libmaxminddb` are excluded. The source is a
fresh `quirin-audit prepare` checkout (`private/fb-26af7778b`, from the
read-only `/home/cosmo/Documents/GitHub/fluent-bit`). The checker packages
were built first by `providers/package.py checkers` (exit 0).

**Pre-filter.** A script kept outside the tree (`private/measure/prefilter.py`)
ran `clang -ast-dump=json` with each unit's production compile command. It
decoded only the main file's function definitions. A function counts only if
it has an automatic, uninitialised, non-array scalar or pointer local passed
directly as a call argument, the only shape a `UninitializedCallArgument` row
reads. It flags these shapes:

- `for-increment-write`: the increment assigns an uninitialised local, or a
  call's result to a variable the initializer does not assign, or holds `&`,
  a call, `?:`, `&&` or `||`;
- `do-continue`;
- `for-body-leaves`: the body ends in `return` or `goto`;
- `for-continue` and `while-continue`.

Result: 0 errors over 723 units. The function counts are
`for-increment-write` 54 (34 units), `do-continue` 3 (3 units),
`for-body-leaves` 12 (10 units), `for-continue` 476 (216 units) and
`while-continue` 148 (122 units). The selection is the 44 units holding one
of the first three flags ([selection-narrow.json](selection-narrow.json),
SHA-256 `c9aa41fb…`: `fluent_bit` 33, `librdkafka` 8, `monkey-libevent` 3).
The `continue`-only units were not run. In a `for` or `while`, rule 11rc adds
`continue` states only to joins that the entry or incoming state already
bounds, so they can only narrow guards and statuses after a loop. That
channel is unmeasured. A first pre-filter run that parsed the whole
translation-unit JSON was stopped by the short lane's 4 GiB hard stop
(`private/measure/prefilter-attempt1-oom.log`) and is discarded.

**Before and after.** `quirin-audit current` (release) ran over the
selection with one audit slot, base then tip, 24 and 23 minutes. "Before" is
the binary built with `source_observations.rs` at `06e2c6c07` swapped in
(`private/measure/bin-base`, SHA-256 `2483c92c…`). The round trip was checked
afterwards. "After" is the binary built at `e2220f6ea`
(`private/measure/bin-tip`, `f90c6331…`).

| Figure | Base | Card |
| --- | --- | --- |
| Unit entries | 45 (`flb_pack.c` has two compile commands) | same |
| Functions | 1441 `[Safe=317 Pending=7 Unknown=1112 Unsafe=5]` | same |
| Source-review observations | 454 | 460 |
| Functions carrying one | 127 | 130 |
| Review rows moved | | **3**, all `Safe` → `Unknown` |
| Custody verdicts moved | | **0** |

Every moved row:

| Function | Base | Card | Added observations |
| --- | --- | --- | --- |
| `fluent_bit/src/flb_downstream_worker.c::downstream_worker_thread` | Safe | Unknown | `:293` argument 1 of `downstream_worker_dispatch_event`: `event` |
| `monkey-libevent/lib/monkey/mk_server/mk_server.c::mk_server_loop_balancer` | Safe | Unknown | `:401` argument 2 of `mk_server_listen_handler`: `event` |
| `monkey-libevent/lib/monkey/mk_server/mk_server.c::mk_server_worker_loop` | Safe | Unknown | `:560` argument 2 of `mk_server_listen_handler`, `:574` argument 1 of an indirect call, `:620` argument 1 of `mk_http_thread_event`, `:624` argument 1 of `mk_fifo_worker_read`: `event` |

All three come from monkey's epoll `mk_event_foreach(event, evl)`:

```c
if (evl->n_events > 0) { event = __ctx->events[0].data.ptr; }
for (__i = 0; __i < evl->n_events;
     __i++, event = ((__i < evl->n_events) ? __ctx->events[__i].data.ptr : NULL))
```

The base walk counted the increment's `event = …` before the body, so the
body's uses were `Safe`. On the first pass, `event` is written only by the
`if` before the loop. The loop runs only when `__i = 0 < evl->n_events`,
which is the same test, but the review does not track that correlation. So
`Unknown` is the honest row. The base `Safe` rested on the wrong order, not on
a proof. `event` is in fact initialised, so these rows record no defect.
`diag.json` SHA-256: base `880bc885…`, tip `31f5a3c1…`. The comparison
script is `private/measure/compare.py`.

## 7. Gates

Scoped card gate on `f82e57e15` (`sh …/private/toolchain/env.sh python3
scripts/gate_scope.py --base 06e2c6c07 --out …/private/gate`), exit 0
([gate.json](gate.json); logs `private/gate/`):

| Step | Exit | Counts |
| --- | ---: | --- |
| submodules | 0 | 1 checked |
| fmt / clippy | 0 / 0 | |
| lean (all; proof root changed) | 0 | 684 audits |
| python | 0 | 938 tests OK |
| rust-suite | 0 | 792 units, 11,387 passed, 0 failed, 25 ignored |
| probes `reevaluation_probe`, `reevaluation_followup` | 0 / 0 | |

A first gate attempt on the same commit failed to build: rust-suite 101 and
both probes 101, with E0464 "multiple candidates for `dylib` dependency
`qcore_c_gateway`". My own earlier targeted `cargo test` runs without
`scripts/test_link_config.py` had rebuilt `libqcore_c_gateway-<hash>.rlib`
beside the wrapper's stale `.so` of the same hash. I removed both with `cargo
clean -p qcore-c-gateway` and deleted the stale `.so`, then reran
(`private/gate-attempt1/`, discarded). The measurement commit after the gate
is records-only.

Targeted checks before the gate:

- `cargo test -p qcore-c-gateway --lib` (1879 passed, which includes
  `loop_walk_order` and `source_observations`), and `--test
  adversarial_never_safe --test source_review_status_witness --test
  source_review_for_increment_order` (6 + 4 + 4 passed).
- `gate_lean.py` on the new module and audit: 0, 1 audit file.
- Host Clippy, and Windows-target Clippy (`cargo clippy --target
  x86_64-pc-windows-msvc -p qcore-c-gateway --lib --test
  source_review_for_increment_order --test adversarial_never_safe -- -D
  warnings`): 0 / 0.
- LLP64 scan over the changed test paths: `0 counted, 0 found`.
- `gen_decision_vectors.py --check` (43 files), `gen_rule_docs.py --check`
  (323 rule files) and `gateway_verdicts.py check --base 06e2c6c07` (42
  locks): 0 / 0 / 0.
- `test_adversarial_enrollment`: 8 OK. `apply_amendments.py --check` and
  `check_report_hygiene.py`: 0 / 0.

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
