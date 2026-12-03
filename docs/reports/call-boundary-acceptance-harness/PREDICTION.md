# CALL-BOUNDARY-ACCEPTANCE-HARNESS prediction

Prepared at base `28c7684c6` after the probe (README, "Probe") and before the
semantic commit. A prediction, not a measurement.

The card adds acceptance fixtures, manifests, the harness's recorder and
extractor, and a Python gate test. It changes no analyser crate, rule,
contract, provider, profile or Lean definition, so the base and tip release
binaries are built from the same analyser source and no verdict on any route
can move.

```measure-prediction
route corpus
none
route system
none
```

The fixture population (44 cases, `contract/acceptance/call-boundary/`) reads
the same at base and tip: every case row `X -> X`. From the probe at the base
binary: 0 false Safe among the 24 invalid controls; 11 of 12 positives Safe
(case 2's `disjoint_work` below Safe, `relational-untested`); 6 of 8
abstentions correct (`object_unsigned` and `object_bool` read provisional
Unsafe); every postcondition and both equivalence groups `unavailable` (no
route writes `call_boundaries`).
