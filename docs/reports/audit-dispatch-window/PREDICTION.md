# AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: prediction

Frozen before the implementation commit and before any tip measurement. Base
`f1ddac93f`; probe commit `966340448`.

## What can move

The change is which task a worker of `parallel::run_ordered` may start: the
window plus a heavy lane of the first `jobs` dispatch-order tasks. Results are
still consumed strictly in task order on the calling thread, so no console
line, report row, count, diagnostic, verdict or evidence field can move, and
no route's row moves. No analyser, rule, contract, profile, provider or Lean
file changes (a scheduling change; nothing modelled changes).

```measure-prediction
route corpus
none
route twelve-home
none
route system
none
route slice
none
```

## Predicted figures (timing device: opt-in current without the two
sync-declaring modules, 16 jobs, the shared 1a9b0d53 prepared inputs)

* **Unit phase** ("units under the loaded contracts"): base about 2,100 s
  (AUDIT-WALL-TIME-MEASURE measured 2,135 s at `95fca963b`); tip under
  1,200 s, bounded below by the slowest unit (about 860 s alone, more under
  contention when the heavy units now overlap). The two heaviest units
  `rdkafka_admin.c` and `rdkafka_mock_handlers.c` overlap on the tip (both
  start within the first minute of the phase).
* **8 jobs:** tip unit phase also under 1,300 s (the lane holds both heavy
  units at 8 jobs: source ranks 0 and 5).
* **Peak RSS** (`wait4`, the audit process): base about 11 GiB; tip within
  +30 % of base (more heavy units run at once early in the phase; retained
  unparked products are at most `2 * jobs` instead of `jobs`).
* **Identity:** every report artifact (`resource-diagnostics*.json`,
  `monkey-source.json`) and the console byte-identical base vs tip at 16 jobs
  and at 8 jobs, and tip 8 vs tip 16.
