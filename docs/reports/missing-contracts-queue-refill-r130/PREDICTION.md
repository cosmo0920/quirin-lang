# R130-REFILL prediction

Written after the probe (`febeafe5e`), before the records change. Base
`9e1ef771a`. A prediction, not a measurement.

The card refills the missing-contracts queue: it adds rows #47-#61 to
`docs/plans/fluent-bit-system-coverage/missing-contracts-queue.md`, updates
that page's header sentence, and commits the measurement scripts and a compact
summary under this directory. It changes no contract, provider module, lock,
Rust, Lean or test file, so no route can read a different input and no row can
move:

```measure-prediction
route system
none
```
