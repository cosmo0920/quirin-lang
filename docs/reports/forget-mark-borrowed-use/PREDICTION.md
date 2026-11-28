# FORGET-MARK-BORROWED-USE: prediction

Committed before the semantic commit. Base `1e7b9a0f1` (integrate/r91: main
plus FORGET-PUBLISHED-STALE-MARK). User decision of 2026-11-28: launch the
follow-up registered by r91.

## What was known when this was written

* **Probe at base** (`8e256d75f`,
  `crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_marked_use.rs`,
  eighteen shapes; the probe commit adds the forget marks and their census
  but no decision reads them). A `Borrowed` actual denoting an object the
  imported `drain`'s `ElementsReleased` clause withdrew is accepted:
  `BOTH_ARMS_USE_AFTER`, `STRAIGHT_USE_AFTER`, `ALIAS_USE` (a copy of the
  binding), `ONE_ARM_USE` (the use on one arm after the drain),
  `ONE_ARM_DRAIN` (the drain on one arm, the use after the join) and
  `LOOP_CARRIED_USE` (use, then drain, in a loop) are `Safe`. Already
  refused or accused at base: a member read, a member store, a member
  actual and an address actual (`UnknownAlias`), a re-publication then a use
  (`UnknownAlias`), a consumption and a return (`CustodyConflict`), a
  release (`ReleaseAfterEscape`). Not marked, `Safe`: a rebinding to a fresh
  acquisition (`REACQUIRED`), a loop whose each iteration uses a fresh
  generation (`LOOP_FRESH_GENERATION`), a use before the drain, an object
  never published.
* **The probe census** (`QCORE_FORGET_USE_CENSUS` over the fixtures) lists a
  borrowed use exactly for the six `Safe` shapes above plus `MEMBER_ACTUAL`
  and `REPUBLISHED` (already refused).
* **Rule 43's own measurement** and r91's: on the Fluent Bit routes no caller
  consumes an `ElementsReleased` clause (derived summaries stay in their
  unit), and r91 measured no row change and no census line on either route.
* Not known when this was written: the gateway-suite census at the probe
  commit and the Fluent Bit runs at base (running).

## Planned change

Rule 43 (4): a `Borrowed` actual (an admitted nested call's included) whose
binding may denote a forget-marked identity refuses, read from the settled
states, with an `Unknown` reason naming the clause (callee and line) and the
use (callee and actual), token `forget-marked-use`. Read-only: the fixed
point and every leak decision are unchanged. A fresh generation (a loop
re-acquisition's shift) is unmarked.

## Predicted movements (opt-in `current --monkey-linked` and the system route, base vs tip)

* **anything -> Safe: 0.** The change only adds an `Unknown` leaf.
* **Safe -> Unknown: 0** expected: no Fluent Bit caller applies a clause.
* **Unsafe -> anything, Unknown -> Unsafe: 0** (no leaf is removed and no
  accusation is added).
* Leaf-only changes (the new reason beside another non-`Safe` leaf): 0
  expected.

**Suite.** The six `Safe` shapes become `Unknown` with the reason;
`MEMBER_ACTUAL` and `REPUBLISHED` gain the reason beside their
`UnknownAlias`; `forget_published`'s `BOTH_ARMS_USE_AFTER` pin becomes
`Unknown` and its `USE_AFTER` pin (`Unsafe`, one leak, `EXIT_WITHHELD`)
gains the reason. Any other suite test the census names moves the same way.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

**Pinned routes** (`quirin-audit measure --declared`) cannot run on this host
(no `build/cycle19` inputs or baselines). The block declares no move on them.
For the integrator: a pinned row whose function borrows an object after a
call applying an `ElementsReleased` clause would move `Safe -> Unknown` (or
gain the reason beside another non-`Safe` leaf); each is to be reported as
unpredicted.
