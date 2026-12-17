# FQ-79 prediction

Written after the implementation commit (`f5ce47ade`) and before any route
measurement. The card changes the null walk only (`State.copies` in
`null_deref/walk.rs`); custody reads none of it, so no custody row moves on
any route.

Null property, slice route (`fluent-bit-tail-pause`, the route the
follow-up was measured on): in `flb_input_pre_run_all` and
`flb_input_exit_all` (static and shared configurations, 4 rows) the rule
14z caller check `ins->p at flb_input_instance_pre_run` / `_exit` moves
from `candidate` to `proved` (`p = ins->p; if (!p) continue;` with no call
in between, so the link is exact and no stable dependency is added). Each
of those rows moves out of Unknown only if no other candidate remains in
it; the walk carries no NULL fact, so no row moves to Unsafe, and no row
moves away from Safe. Other rows may gain proved checks where the same
shape (a tested copy of a tracked path, then a read of the path) occurs.

```measure-prediction
route slice
none
```
