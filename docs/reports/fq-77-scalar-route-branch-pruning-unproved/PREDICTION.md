# FQ-77: prediction

Committed before either measurement ran. Card base `892c0d37b`; the branch
starts at `fa88eb594`, two commits past it, and the measured trees are that tip.

## What is measured

The follow-up's discharge: re-run the SCALAR-ROUTE-EXIT-EDGE census with branch
pruning disabled, and diff the verdicts. The wave-37 harness read the 185-unit
Cycle 19 pinned corpus. That corpus's prepared inputs (`build/cycle19`) do not
exist on this host. The measurement therefore uses main's production route:
`quirin-audit prepare --revision da48bebbd878116853252914d9766491449e770f --run
--fb-plugin`. `--fb-plugin` is the narrowest target that covers every Safe
function the question asks about. It is run twice:

* **census**: the branch tip plus a read-only census of the edges
  `refine_edge` calls `Infeasible`, at the settled states
  (`scripts/branch_pruning_patch.py census`);
* **noprune**: the same census, and every such edge at a node that is not a
  loop header is kept. This is done in the work list and in both leak-witness
  replays (`scripts/branch_pruning_patch.py noprune`). Exit edges are already
  kept. Loop body edges stay pruned, because `SCALAR-ROUTE-BACK-EDGE-UNDEFENDED`
  owns them.

Neither patch lands.

## Predicted

1. **Census reach.** The value route prunes `if` arms through the
   `empty_targets` arm (`T *p = NULL; ... if (p) release(p);` on a path that
   never assigned `p`) and the `known_non_null` arm (`if (!p) return; ...
   if (p) ...`). Both arms occur. Predicted order: hundreds of edges on the
   283-unit plugin route, more than the 154 measured on the 185-unit corpus.
2. **Dependence is non-zero.** Some functions that are `Safe` at the tip move
   to non-`Safe` when the pruned arm is kept. The cleanup idiom
   `if (p) flb_free(p);` after a path on which `p` is still `NULL` is
   common in Fluent Bit's error labels. Keeping its non-null arm releases a
   binding with no identity, and keeping a `known_non_null` test's null arm
   skips a release, so the owned site reaches the exit live.
3. **Direction.** Keeping an arm adds a path and so can only add
   diagnostics. No function is predicted to move toward `Safe`. A move toward
   `Safe`, or a move in a function with no census row, would be a finding.
   It would be investigated and reported, not explained away.
4. **Landed verdicts.** None moves. The card's landed change adds no Rust
   decision. It adds a Lean statement of the premise the pruning rests on,
   and pinned controls that drive the arm, its premise and its `volatile`
   boundary through the real gateway.
