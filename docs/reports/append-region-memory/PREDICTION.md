# APPEND-REGION-MEMORY prediction

Prepared at base `0d4824989` after the probe (README, "Probe") and before the
semantic commit. A prediction, not a measurement.

The card changes how a test reader consumes `RegionSummary`'s span
enumeration (a visitor instead of a vector), not what the region import
admits or refuses, and no analyser route calls `span` or `expand` (only the
`#[cfg(test)]` readers in `tests/unit/ledger_append_region.rs` do). No rule,
contract, profile or Lean definition changes. No verdict on any route can
move, so, as the brief directs, no route is measured.

```measure-prediction
route corpus
none
route system
none
route slice
none
```

Expected test-side effects: the whole-append readers' peak resident set
falls from 13-14 GB to the import's own (well under 2 GB per test); every
row-for-row assertion holds unchanged; the visitor yields the vector walk's
chains byte for byte.
