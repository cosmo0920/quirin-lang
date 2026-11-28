# FORGET-PUBLISHED-STALE-MARK: rule 43's forget reads the may-published set, so it is monotone

Card FORGET-PUBLISHED-STALE-MARK, user decision of 2026-11-28 (a follow-up
registered by SETTLED-LEAK-MARK-LEAFLESS, r87). Base `431700364` (main, r90).
Commits, in order:

1. probe `49318de43`: fixtures pinning the base's rows in both arm orders
   (analysis unchanged);
2. [PREDICTION.md](PREDICTION.md) and the measurement scripts `17b168d90`;
3. implementation `3be7d6a27` (the measured tip; later commits change only
   this report and its evidence).

Gateway rule [43](../../agents/gateway.md#constraint-43) (4) is amended in
place, and rule [84](../../agents/gateway.md#constraint-84) gains an amendment
for its replay cut. Rule 6 gains an amendment line. Rule 11c is unchanged. No
new rule id is taken (99 is unused). New Lean module
`QCore.ForgetPublishedJoin` with `proof/AuditForgetPublishedJoin.lean`,
registered under rule 43 in `crates/gateway-rules/registry.toml`.

## 1. Probe at base

Fixtures in
`crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_published.rs`
(a module of an existing test target). Each shape has two programs whose arms
reach the join in opposite orders. The callee is the imported `drain` with
rule 43's `ElementsReleased` clause. Each cell is status, leak count and
other leaves. `EW` is rule 11c's `exit withholds a possibly-live obligation
…`. `RAE` is `ReleaseAfterEscape`.

| shape | order 1 base | order 2 base | both orders, tip |
|---|---|---|---|
| `JOINED` (one-arm publication, drain after the join) | Unsafe 1 | Unsafe 1 `EW` | **Unsafe 1 `EW`** |
| `USE_AFTER` (same, then `q_use(x)`) | Unsafe 1 | Unsafe 1 `EW` | **Unsafe 1 `EW`** |
| `LOOP_ONE_PATH` (publication on a `break` path, drain after the loop) | Unsafe 1 | Unsafe 1 | **Unsafe 1 `EW`** |
| `LOOP_CARRIED` (each iteration publishes a fresh generation) | Safe | Safe | Safe |
| `BOTH_ARMS` (publication on both arms) | Safe | Safe | Safe |
| `DRAIN_BEFORE_JOIN` (publish and drain on one arm) | Unsafe 1 `EW` | Unsafe 1 `EW` | Unsafe 1 `EW` |
| `NO_DRAIN` | Unsafe 1 | Unsafe 1 | Unsafe 1 |
| `UNLINKED` (publish and unlink on one arm) | Unsafe 1 | Unsafe 1 | Unsafe 1 |
| `RELEASE_AFTER` (same as `JOINED`, then `q_free(x)`) | Unsafe 0 `RAE` | Unsafe 0 `RAE` | Unsafe 0 `RAE` |
| `BOTH_ARMS_USE_AFTER` (added at the tip, not run at base) | — | — | Safe |

Order 1 is the unpublished (or open, plain, then-arm, exit-edge) arm first.

**Settled marks** ([evidence/probe-marks.json](evidence/probe-marks.json),
from `QCORE_MARK_CENSUS` over these fixtures with
[scripts/probe_marks.py](scripts/probe_marks.py)). At base, `JOINED`,
`USE_AFTER` and `RELEASE_AFTER` mark `x` at the settled exit only in the
published-first order. In that order the census's marker list is empty: no
step of the settled replay produces the mark, so it is a stale iterate's.
At base `LOOP_ONE_PATH` and `LOOP_CARRIED` are never marked: the must set
lost the publication at the join, so the drain withdrew nothing even though
one path into it had published `x`. At the tip, every program marks the same
`(exit, site)`, produced by the drain (marker line 23 or 24), with the same
`witnessed` and `claimable` in both orders. Only `held` still differs by
order. It records whether an iterate held a report, which is rule 6's
recorded fact and not a settled state, and no decision reads it for these
candidates.

## 2. The change

**Why the forget was not monotone.** `forget_published` read
`AbstractState::published`, which joins by intersection, and added marks,
which join by union. One more arriving path that had not published `x`
therefore made the forget withdraw less. The work list seeds a node from its
first edge and accumulates every output into the successor. So the
published-first iterate's mark outlived the join that dropped `x`.

**Choice between the two candidate approaches.**

* (a) Mark every site published on some arriving path.
* (b) Recompute the marks from the settled published set.

(b) leaves `x` unmarked after the drain although one path published it and
the drain may have released it. That is the base's unpublished-first state,
which trusts a published object across the call; rule 43 forbids exactly
that. (a) only adds marks, so fail-closed settles the choice. (a) is
implemented.

`crates/qcore-c-gateway/src/legacy_forget_published.rs` (new,
`forget_published_route`):

* `AbstractState::published_may` holds the sites some arriving path
  published. It joins by union (`join`) and is a superset of `published`.
  `publish` and `unpublish` change both sets together.
* `forgettable` gives the sites the forget withdraws: `published ∪
  published_may`, or `published` alone with rule 43 off. `forget` then clears
  both sets.
* **Rule 84's replay cut** (`applies_clause`, `cuts`). The new mark joins
  the paths that never published `x` too. Without a cut, the open arm's leak
  in `JOINED`, `USE_AFTER` and `LOOP_ONE_PATH` lost its witness: an
  uncommitted experiment gave `Unknown` in both orders, with `EW` and the
  `mark-without-refusal` reason. So, in a function that applies a clause,
  rule 84's restricted replay for `x` also cuts every edge whose state
  may-publishes `x`. The paths it keeps never published `x`, or unlinked it,
  so the forget marks `x` on none of them (premise P-LERI-CALLER-PUBLISHED,
  unchanged). A cut only removes paths, so it adds no witness. The uncut
  replay is unchanged, and so is its `debug_assertions` check.

**Moves possible.**

* A leaf `EW` added beside a leak.
* `Safe -> Unknown` where a new mark withholds an exit that no witness
  carries.
* `Unsafe -> Unknown` for a leak whose only live path published and then
  unlinked the identity before a drain.

Nothing can move to `Safe`.

**Hooks in shared files** (each commented with the card name):

* `legacy_transfer.rs`: the `published_may` field, and one line in
  `AbstractState::join` after the published join.
* `legacy_container_publication.rs`: the publication
  (`forget_published_route::publish`), the restored unlink and
  `take_foreign_custody` (`unpublish`).
* `legacy_loop_generations.rs`: one `replace_in` line for `published_may`
  in the generation shift.
* `legacy_element_release.rs`: `forget_published` reads `forgettable` and
  calls `forget`.
* `legacy_joined_leak_witness.rs`: `fixed_point` computes `clause` and adds
  `cuts` to the edge cut, and `witness` adds `cuts` to `carries`.
* `legacy_c.rs`: one `mod forget_published_route` line after
  `mark_leafless_route`.
* `crates/gateway-rules/registry.toml`: rule 43's `lean` list (the
  generated `gateway_rule_registry.rs` follows).
* `tests/cross_unit_elements_released.rs`: the trailing `#[path] mod
  forget_published;` line (no new test target).
* `tests/cross_unit_elements_released/mark_leafless.rs`: the `JOINED`
  unpublished-first pin gains `EW`.

**Lean** (`QCore.ForgetPublishedJoin`, per identity: `must`, `may`, `mark`):

* `forget_is_monotone`, on states keeping `must → may`;
* `the_base_forget_is_not_monotone`;
* `settle_is_the_forget_of_the_join` and `settle_is_order_independent`,
  where `settle` is the work list at the drain: the first arrival alone,
  then the join, accumulated;
* `the_base_read_the_schedule`;
* `every_may_published_identity_is_marked`, `the_base_marks_are_kept` and
  `a_single_path_is_unchanged`;
* the invariant lemmas `inv_path`, `inv_join` and `inv_forget`;
* `the_cut_replay_adds_no_mark` and `the_cut_only_removes_paths`;
* `joined_open_arm_is_unmarked_in_both_orders`;
* `vectors_hold`.

Axioms: none, or `propext` at most. There is no `sorry` and no project
axiom. `tests/unit/legacy_forget_published.rs` parses `vectors` from the Lean
file and checks `VECTORS`. It also runs the Rust `forget_published` and
`AbstractState::join` through `settle` in both orders: the result is
order-independent and equals the forget of the join. It checks the base
forget's order dependence, and the join, unlink, forget and cut directly.

## 3. Census and measurement

**Gateway suite** (`QCORE_MARK_CENSUS`, feature `indirect-census`, each run
from its own `git archive` tree with libevent extracted,
[scripts/suite-census.sh](scripts/suite-census.sh)).

* Base, at the probe commit: 221 marked exit lines. Raw stream sha256
  `87643f59…`.
* Tip: 281 lines. Raw stream sha256 `fa7b0ea2…`.

[evidence/suite-census-diff.json](evidence/suite-census-diff.json) reduces
each line to its test, function, exit, acquisition, witnessed, claimable and
leaves. Every changed line is in two tests: this card's
`forget_published_rows_in_both_orders`, which also gained the
`BOTH_ARMS_USE_AFTER` shape at the tip, and `mark_leafless::both_orders_of_a_leafless_mark_decide_the_same`
(`JOINED`'s unpublished-first program is now marked). No other suite test
gained or lost a marked exit. Both census runs exit 101 only for the two
`qcore-c-gateway` lib tests that read `git ls-files`
(`arm_obligations::…no_host_reads_an_admission…` and
`census_sink_inventory::every_declared_sink_forces_one_job`). They cannot
run in a `git archive` tree (4,503 passed at base and 4,508 at tip, 2 failed
each), as r87 recorded. In the worktree the whole `qcore-c-gateway` suite
passed at the tip: 4,506 passed, 0 failed.

**Fluent Bit 046accf6**, prepared inputs `private/fb-046accf6` (read-only).
Each run used its own `git archive` tree and its own release `quirin-audit`
built with `indirect-census`, through `scripts/gate_slot.py audit`
([scripts/run.sh](scripts/run.sh), [opt-in-current.sh](scripts/opt-in-current.sh),
[system.sh](scripts/system.sh); totals and digests in
[evidence/totals.json](evidence/totals.json), from
[scripts/collect_totals.py](scripts/collect_totals.py)):

| run | tree | binary sha256 | started / finished (UTC) | exit | Safe / Pending / Unknown / Unsafe | census lines |
|---|---|---|---|---:|---|---:|
| opt-in base | `431700364` | `2918b2af4258a8a0…` | 11:27:18 / 12:40:48 | 0 | 1,221 / 2 / 3,574 / 7 | 0 |
| opt-in tip | `3be7d6a27` | `888d6ad51a7ebc2c…` | 13:30:48 / 14:10:13 | 0 | 1,221 / 2 / 3,574 / 7 | 0 |
| system base | `431700364` | as opt-in base | 12:40:48 / 12:47:43 | 0 | 124 / 0 / 320 / 4 | 0 |
| system tip | `3be7d6a27` | as opt-in tip | 14:10:13 / 14:16:22 | 0 | 124 / 0 / 320 / 4 | 0 |

**Moved rows: none** on either route
([evidence/moved-rows.json](evidence/moved-rows.json)). `changed_rows.py`
finds no row whose status or leaf multiset differs. Neither route has a
census line at base or tip. No Unknown -> Safe move needs justifying, and no
leaf changed.

**Against the prediction.** Every corpus figure is at its predicted value, 0.
In the suite, only the fixtures moved: `JOINED`, `USE_AFTER` and
`LOOP_ONE_PATH` now have one row per shape, and `mark_leafless`'s `JOINED`
pin gained `EW`, all as predicted.

**Pinned routes** (`quirin-audit measure --declared`) cannot run on this host:
there are no `build/cycle19` inputs or baselines. They were not run, and
nothing is reported for them.

## 4. Gate

`sh private/toolchain/env.sh python3 scripts/gate_scope.py --base 431700364
--out <worktree>/private/gate` at head `3be7d6a27`, logs in the worktree's
`private/gate/`; see the card's hand-back for exits and counts. Also run:

* the LLP64 fixture scan over the changed test files: exit 0, "0 counted,
  0 found";
* `cargo clippy -p qcore-c-gateway --features indirect-census --all-targets
  -- -D warnings`: exit 0;
* `lake build QCore.ForgetPublishedJoin` and the audit file: no axioms
  beyond `propext`.

No provider file changed.

## 5. Ledger and follow-ups

**FORGET-PUBLISHED-STALE-MARK** is retired in
[integration-amendments.json](integration-amendments.json).

Registered: **FORGET-MARK-BORROWED-USE**. Rule 43's text says a later
unlink, release or use of a withdrawn object refuses. Yet
`BOTH_ARMS_USE_AFTER` (published on both arms, `drain(q); q_use(x);`) is
`Safe` at the tip. Both arms publish `x`, so the must set holds it and this
program's forget is the base's. A
borrowed use of a forget-marked `ESCAPED` object is neither refused nor
reported. This card does not change it: it is order-independent and
outside the forget's join.

**Boundary kept.** A leak whose only live path published and then unlinked
the identity before a drain is now cut from rule 84's witness, and so is
withdrawn. Neither census shows such a case.

**Files likely to conflict.**

* `crates/qcore-c-gateway/src/legacy_transfer.rs`: the `published_may`
  field after `published`, and its join line.
* `crates/qcore-c-gateway/src/legacy_joined_leak_witness.rs`:
  `fixed_point`'s cut and `witness`'s `carries`.
* `crates/qcore-c-gateway/src/legacy_container_publication.rs`: three
  steps in `apply_with` and `take_foreign_custody`.
* `crates/qcore-c-gateway/src/legacy_loop_generations.rs`: `rename`.
* `crates/qcore-c-gateway/src/legacy_element_release.rs`: `forget_published`.
* `crates/qcore-c-gateway/src/legacy_c.rs`: the `mod` line after
  `mark_leafless_route`.
* `crates/qcore-c-gateway/tests/cross_unit_elements_released.rs`: the
  trailing module line.
* `crates/gateway-rules/registry.toml`: rule 43's `lean` list.
* The rule texts `docs/agents/rules/43.md`, `84.md` and `6.md`.
* Generated files: `docs/agents/gateway.md`, `docs/agents/README.md`,
  `proof/QCore.lean` and `gateway_rule_registry.rs`. Rerun the generators on
  a conflict.

## Increment paragraph

The paragraph to prepend is the `increment_paragraph` of
[integration-amendments.json](integration-amendments.json).
