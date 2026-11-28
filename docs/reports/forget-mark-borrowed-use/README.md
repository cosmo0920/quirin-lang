# FORGET-MARK-BORROWED-USE: a borrowed use of an object rule 43's forget withdrew refuses

Card FORGET-MARK-BORROWED-USE, user decision of 2026-11-28 (a follow-up
registered by FORGET-PUBLISHED-STALE-MARK, r91). Base `1e7b9a0f1`
(integrate/r91). Commits, in order:

1. probe `8e256d75f`: the forget marks, their census and eighteen fixture
   shapes pinned at base (no decision reads the marks);
2. [PREDICTION.md](PREDICTION.md) and the measurement scripts `515f91511`;
3. implementation `4f814b11a` (the measured tip; later commits change only
   this report and its evidence).

Gateway rule [43](../../agents/gateway.md#constraint-43) (4) is amended in
place. No new rule id is taken (102 stays free). New Lean module
`QCore.ForgetMarkedUse` with `proof/AuditForgetMarkedUse.lean`, registered
under rule 43 in `crates/gateway-rules/registry.toml`.

## 1. Probe at base

Fixtures in
`crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_marked_use.rs`
(a module of an existing test target). The callee is the imported `drain`
with rule 43's `ElementsReleased` clause; `x` is acquired at line 21 and
published by `mk_list_add` unless stated. Each cell is status, leak count and
leaves. `UA` is `UnknownAlias { x }`, `CC` `CustodyConflict`, `RAE`
`ReleaseAfterEscape`, `R` the new `forget-marked-use` reason.

| shape | program after the publication | base | tip |
|---|---|---|---|
| `BOTH_ARMS_USE_AFTER` | published on both arms; `drain(q); q_use(x);` | Safe | **Unknown `R`** |
| `STRAIGHT_USE_AFTER` | `drain(q); q_use(x);` | Safe | **Unknown `R`** |
| `ALIAS_USE` | `y = x` before; `drain(q); q_use(y);` | Safe | **Unknown `R`** |
| `ONE_ARM_USE` | `drain(q); if (flag) q_use(x);` | Safe | **Unknown `R`** |
| `ONE_ARM_DRAIN` | `if (flag) drain(q); q_use(x);` | Safe | **Unknown `R`** |
| `LOOP_CARRIED_USE` | `while (flag) { q_use(x); drain(q); … }` | Safe | **Unknown `R`** |
| `MEMBER_ACTUAL` | `drain(q); q_use(x->payload);` | Unknown `UA` | Unknown `UA` **`R`** |
| `REPUBLISHED` | `drain(q); mk_list_add(x); q_use(x);` | Unknown `UA` | Unknown `UA` **`R`** |
| `MEMBER_READ` | `drain(q); q->total = x->close;` | Unknown `UA` | unchanged |
| `MEMBER_STORE` | `drain(q); x->close = 1;` | Unknown `UA` | unchanged |
| `ADDRESS_ACTUAL` | `drain(q); q_use(&x->_head);` | Unknown `UA` | unchanged |
| `CONSUMED_ACTUAL` | `drain(q); q_transfer(x);` | Unsafe `CC` | unchanged |
| `RELEASED_ACTUAL` | `drain(q); q_free(x);` | Unsafe `RAE` | unchanged |
| `RETURNED` | `drain(q); return x;` | Unsafe `CC` | unchanged |
| `REACQUIRED` | `drain(q); x = q_alloc(); q_use(x); q_free(x);` | Safe | Safe |
| `LOOP_FRESH_GENERATION` | each iteration: acquire, `q_use(x)`, publish, drain | Safe | Safe |
| `USE_BEFORE` (near miss) | `q_use(x); drain(q);` | Safe | Safe |
| `NEVER_PUBLISHED` (near miss) | not published; `drain(q); q_use(x); q_free(x);` | Safe | Safe |

`forget_published.rs` (r91's fixtures): `BOTH_ARMS_USE_AFTER` moves from
`Safe` to `Unknown R` in both arm orders, and `USE_AFTER` (one-arm
publication) keeps `Unsafe`, one leak, `EXIT_WITHHELD`, and gains `R`.

Why the base accepted it: every position but a `Borrowed` one requires a
live identity with no unresolved mark (a release, a consumption, a member
access through `->`, a publication, an unlink), so the forget's mark already
refused it. A `Borrowed` actual has only the borrow-liveness pass
(`crate::borrow_liveness`), which refuses a definitely released identity and
declines (`NotDecided`) an identity under an unresolved effect. A published
object is `ESCAPED`, not `RELEASED`, so nothing refused.

The three accusations at base (`CC` for a consumption and a return, `RAE`
for a release) are about the caller's own custody of an object it handed to a
container; none says that `drain` released `x`, and this card leaves them.

## 2. The change

`crates/qcore-c-gateway/src/legacy_forget_marked_use.rs` (new,
`forget_marked_use_route`):

* `AbstractState::forget_marked` maps each identity the forget at a clause
  withdrew, and each object contained in or field-linked from one (the
  closure the unresolved mark reaches), to the clauses (`(line, callee)`).
  It joins by union, so it is a may-fact, carried by a loop's back edge. A
  loop generation shift moves an identity's marks to the earlier generation,
  so the fresh acquisition at the site is unmarked; a name rebound to
  another acquisition denotes another identity.
* `refuse_uses`, read from the settled states after rule 84's decisions
  (beside `require_live_borrowed_actuals`): a `Borrowed` actual of a contract
  call, an admitted nested call's included, whose binding (its root's for a
  member path or an address) may denote a forget-marked identity records an
  `Unsupported` leaf, verdict `Unknown`, at the use's line:
  "borrowed actual `x` of `q_use` may denote an object the ElementsReleased
  clause of `drain` at line 22 released (forget-marked-use)".
* Never an accusation: the clause says the call *may* release what it
  reaches. The pass writes no state, so the fixed point, every leak decision
  and rule 84's witness are unchanged.

**Choices.** Only `Borrowed` positions are read: every other position
already refuses or accuses (section 1), and adding the reason beside them
would only add leaves. A re-publication does not clear a mark (publishing a
possibly released object is itself refused). Rules 84, 6 and 11c are
untouched: the pass runs after rule 84 decides, adds no mark, and an
`Unknown` leaf withholds no exit.

**Hooks in shared files** (each commented with the card name):

* `legacy_transfer.rs`: the `forget_marked` field after `published_may`,
  one join line after `published_may`'s, and the `refuse_uses` call after
  `require_live_borrowed_actuals`.
* `legacy_container_publication.rs`: the `ElementsReleased` arm of
  `apply_with` (read the withdrawn set, forget, mark).
* `legacy_loop_generations.rs`: one line in `rename`.
* `legacy_c.rs`: one `mod forget_marked_use_route` line after
  `forget_published_route`.
* `crates/gateway-rules/registry.toml`: rule 43's `lean` list (the generated
  `gateway_rule_registry.rs` follows).
* `tests/cross_unit_elements_released.rs`: the trailing `#[path] mod
  forget_marked_use;` line (no new test target).
* `tests/cross_unit_elements_released/forget_published.rs`: the
  `BOTH_ARMS_USE_AFTER` and `USE_AFTER` pins.

**Lean** (`QCore.ForgetMarkedUse`; per identity `may`, `marked`,
`unresolved`; a function's verdict is the join of its leaves):

* `a_forget_marked_use_is_never_safe` (whatever the other leaves) and
  `the_base_accepted_the_use`;
* `the_refusal_never_accuses` (`Unsafe` only if another leaf is);
* `the_forget_marks_every_may_published_identity`, `the_join_keeps_the_mark`,
  `the_refusal_is_monotone`;
* `a_fresh_generation_clears_the_mark`, `the_shift_moves_the_mark`,
  `an_unpublished_identity_is_unmarked`;
* `vectors_hold`, six rows naming the fixture shapes.

Axioms: `propext` and `Quot.sound` at most; no `sorry`, no project axiom.
`tests/unit/legacy_forget_marked_use.rs` parses `vectors` from the Lean file
and runs each row through the Rust forget, join and generation shift.

## 3. Census and measurement

**Gateway suite** (`QCORE_FORGET_USE_CENSUS`, feature `indirect-census`,
over a `git archive` of the probe commit `8e256d75f` with libevent
extracted, [scripts/suite-census.sh](scripts/suite-census.sh), reduced by
[scripts/suite_census.py](scripts/suite_census.py) into
[evidence/suite-census.json](evidence/suite-census.json)). 88 raw lines,
seven distinct uses, all in two tests: this card's
`forget_marked_use::forget_marked_use_rows` and r91's
`forget_published::forget_published_rows_in_both_orders` (`USE_AFTER` and
`BOTH_ARMS_USE_AFTER`). No other suite test, and so no production-shaped
fixture, has a borrowed use of a forget-marked identity. The run exits 101
only for the two `qcore-c-gateway` lib tests that read `git ls-files` and
cannot run in an archive tree (4,514 passed, 2 failed), as r87 and r91
recorded; in the worktree the whole suite passed (section 4).

**Fluent Bit 046accf6**, prepared inputs `private/fb-046accf6` (read-only).
Each run used its own `git archive` tree and its own release `quirin-audit`
through `scripts/gate_slot.py audit` ([scripts/run.sh](scripts/run.sh),
[opt-in-current.sh](scripts/opt-in-current.sh),
[system.sh](scripts/system.sh)); the tip binary was built with
`indirect-census` and `QCORE_FORGET_USE_CENSUS` set. Totals and digests in
[evidence/totals.json](evidence/totals.json), from
[scripts/collect_totals.py](scripts/collect_totals.py):

| run | tree | binary sha256 | started / finished (UTC, 2026-11-28) | exit | Safe / Pending / Unknown / Unsafe | census lines |
|---|---|---|---|---:|---|---:|
| opt-in base | `1e7b9a0f1` | `2f61230181760ca6…` | 15:03:39 / 16:07:56 | 0 | 1,221 / 2 / 3,574 / 7 | — |
| opt-in tip | `4f814b11a` | `a0ccdc1758fdc690…` | 16:41:08 / 17:38:05 | 0 | 1,221 / 2 / 3,574 / 7 | 0 |
| system base | `1e7b9a0f1` | as opt-in base | 16:07:56 / 16:13:55 | 0 | 124 / 0 / 320 / 4 | — |
| system tip | `4f814b11a` | as opt-in tip | 17:38:05 / 17:44:21 | 0 | 124 / 0 / 320 / 4 | 0 |

**Moved rows: none** on either route
([evidence/moved-rows.json](evidence/moved-rows.json)): `moved.py` finds no
status move and `changed_rows.py` no row whose leaf multiset differs. Neither
tip report contains the `forget-marked-use` reason, and the tip census
stream is empty: no Fluent Bit function borrows an object after a call
applying an `ElementsReleased` clause (rule 43's derived summaries stay in
their unit on these routes). No Unknown -> Safe move needs justifying, and no
production row depended on the gap.

**Against the prediction.** Every corpus figure is at its predicted value, 0.
In the suite, only the predicted fixtures moved: the six `Safe -> Unknown`
shapes, the reason added to `MEMBER_ACTUAL` and `REPUBLISHED`, and r91's
`BOTH_ARMS_USE_AFTER` (`Safe -> Unknown`) and `USE_AFTER` (reason added).

**Pinned routes** (`quirin-audit measure --declared`) cannot run on this host:
there are no `build/cycle19` inputs or baselines. They were not run, and
nothing is reported for them.

## 4. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 1e7b9a0f1
--out <worktree>/private/gate` at head `4f814b11a` (mode full: the diff
reaches `qcore-c-gateway`): exit 0, all eight steps at exit 0
([evidence/gate-summary.json](evidence/gate-summary.json); logs in the
worktree's `private/gate/`). Rust suite: 728 units, 773 summaries, 10,482
passed, 0 failed, 24 ignored. Lean: 543 audits. Python: 834 tests. fmt,
Clippy, submodules and both reevaluation examples at exit 0. No test failed
at base or tip in the worktree. Also run:

* `cargo clippy -p qcore-c-gateway --features indirect-census --all-targets
  -- -D warnings`: exit 0;
* `lake build QCore.ForgetMarkedUse` and the audit file: no warning, axioms
  `propext` and `Quot.sound` at most;
* the LLP64 fixture scan over the changed test files, and
  `scripts/check_report_hygiene.py` (the hand-back lists their exits).

No provider file changed. Later commits change only this report.

## 5. Ledger and follow-ups

**FORGET-MARK-BORROWED-USE** is retired in
[integration-amendments.json](integration-amendments.json).

No follow-up is registered. Boundaries kept, each fail-closed:

* The mark is a may-fact, so in r91's `USE_AFTER` the arm that never
  published `x` also has its use refused after the join (the join cannot
  tell the paths apart); the row was already `Unsafe` for its leak.
* Only contract-call `Borrowed` actuals are read. Every other use found
  refuses or is accused already (section 1); a use through an uncontracted
  call refuses as uncontracted.
* The base accusations of a consumption, a return (`CustodyConflict`) and a
  release (`ReleaseAfterEscape`) of a published object are about the caller's
  own custody, not about `drain`; they are unchanged and say nothing about a
  release by the clause.

**Files likely to conflict.**

* `crates/qcore-c-gateway/src/legacy_transfer.rs`: the `forget_marked`
  field and its join line (after FORGET-PUBLISHED-STALE-MARK's), and the
  `refuse_uses` call after `require_live_borrowed_actuals`.
* `crates/qcore-c-gateway/src/legacy_container_publication.rs`: the
  `ElementsReleased` arm of `apply_with`.
* `crates/qcore-c-gateway/src/legacy_loop_generations.rs`: `rename`.
* `crates/qcore-c-gateway/src/legacy_c.rs`: the `mod` line after
  `forget_published_route`.
* `crates/qcore-c-gateway/tests/cross_unit_elements_released.rs`: the
  trailing module line.
* `crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_published.rs`:
  two pins.
* `crates/gateway-rules/registry.toml`: rule 43's `lean` list.
* `docs/agents/rules/43.md`.
* Generated files: `docs/agents/gateway.md`, `docs/agents/README.md`,
  `proof/QCore.lean` and `gateway_rule_registry.rs`. Rerun the generators on
  a conflict.

## Increment paragraph

The paragraph to prepend is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).
