# ADMIN-UNIT-SLOWDOWN prediction

Written after the probe and before any code change, on base `112753f1b`.
This is a prediction, not a measurement.

Measured first (one-unit opt-in `current`, timing device, uncontended):
`rdkafka_admin.c` takes 694.6 s and 692.1 s at `f1ddac93f`, 1,624.7 s and
1,659.6 s at the base. A stack-sampled base run spends 31.6 % of the unit in
`callback_member_closure::closure_prepared`, recomputing the run's closure of
the same callback members at every retaining call of every CFG build, and
about 4 % in the hand-off presence scan of
`legacy_handoff_direct::stored_returns`.

Two changes, neither of which decides anything:

1. `RunMemberFacts::closure` keeps each member's answer. It is a function of
   the member and of facts that do not change after the pre-pass; the
   prepared index beside it already rests on that.
2. `stored_returns` collects the hand-off names once, then scans the tokens
   against that set instead of looking each token up in the whole retaining
   table.

Expected: the unit falls by about a third, to 1,050-1,200 s, with the same
two whole-unit passes and the same number of CFG builds. The second pass
(FQ-41's `Pending` rows) is a soundness check and stays. No verdict row,
diagnostic, report byte or lock moves:

```measure-prediction
route system
none
```

A moved row or a differing report byte refutes this and stops the change.
