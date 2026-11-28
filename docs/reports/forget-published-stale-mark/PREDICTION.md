# FORGET-PUBLISHED-STALE-MARK: prediction

Committed before the implementation commit. Base `431700364` (main, r90).
User decision of 2026-11-28: launch the card registered by r87
(SETTLED-LEAK-MARK-LEAFLESS).

## What was known when this was written

* **Probe at base** (`49318de43`,
  `crates/qcore-c-gateway/tests/cross_unit_elements_released/forget_published.rs`),
  nine shapes in two arm orders each. The base read the order in two of
  them: `JOINED` (one-arm publication, the drain after the join) and
  `USE_AFTER` (the same, `x` used after the drain) are `Unsafe`, one leak,
  in both orders, with rule 11c's `EXIT_WITHHELD` refusal only when the
  publishing arm arrives first. The settled exit marks `x` only in that
  order, and no settled step produces the mark (the probe census's
  `markers` list is empty). `LOOP_ONE_PATH` (a publication on a `break`
  path, the drain after the loop) and `LOOP_CARRIED` (each iteration
  publishes a fresh generation) carry no mark in either order: the must set
  loses the publication at the join, so the drain withdraws nothing. The
  other shapes (publication on both arms, a drain before the join, no drain,
  an unlink before the join, a release after the drain) read no order.
* **The implementation's fixture rows** were observed in the working tree
  before this commit: both orders of `JOINED`, `USE_AFTER` and
  `LOOP_ONE_PATH` are `Unsafe`, one leak, with `EXIT_WITHHELD`; every other
  shape keeps its base row. Without the replay cut (an experiment, not
  committed) `JOINED`, `USE_AFTER` and `LOOP_ONE_PATH` were `Unknown` in
  both orders, with `EXIT_WITHHELD` and the `mark-without-refusal` reason.
* **Rule 43's own measurement** (base `74105dd0e`): on the Fluent Bit routes no
  caller consumes an `ElementsReleased` clause (derived summaries stay in
  their unit). r87's census found no Fluent Bit function with a marked exit
  beside no `Unknown` leaf.
* Not known when this was written: the suite census at the probe commit and
  the Fluent Bit runs at base (running).

## Planned change

Rule 43 (4): the forget marks every site some path into the call published
(a may-published set joined by union, maintained beside `published` at every
publication, unlink, fresh custody and generation shift), so it is monotone
and the work list's settled states do not depend on the arm order. Rule 84's
restricted replay for an identity, in a function that applies a clause, also
cuts an edge whose state may-publishes it, so the arm that never published
it keeps its witness.

## Predicted movements (opt-in `current --monkey-linked` and the system route, base vs tip)

* **anything -> Safe: 0.** The forget only adds marks; the cut only removes
  paths from a witness.
* **Safe -> Unknown or Unsafe: 0** expected. Possible only in a function that
  applies an `ElementsReleased` clause after a join of paths that published
  differently (a new mark withholds an exit).
* **Unsafe -> Unknown: 0** expected (a leak whose only live path published
  and unlinked the identity before a drain).
* **Unknown -> Unsafe: 0** expected.
* Leaf-only changes (an added `EXIT_WITHHELD` beside a leak): 0 expected.

The expected value of every figure is 0, for the reasons above.

**Suite.** The fixture pins of `JOINED`, `USE_AFTER` and `LOOP_ONE_PATH`
change to one row per shape; `cross_unit_elements_released::mark_leafless`'s
`JOINED` pin gains `EXIT_WITHHELD` in its unpublished-first order. No other
suite test is expected to move.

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
For the integrator: a pinned row in a function that applies an
`ElementsReleased` clause after a one-sided publication would gain
`EXIT_WITHHELD` beside its leak (or move `Safe -> Unknown` if the identity is
not witnessed); each is to be reported as unpredicted.
