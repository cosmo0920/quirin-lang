# AUDIT-WALL-TIME-MEASURE: prediction

Frozen before the `-j2` change and before any tip measurement. Base
`95fca963b` (r125); probe commit `1d21b1abe`.

## What can move

The only code change is the job count of `prepare`'s `cmake --build` steps.
No analyser, rule, contract, profile, provider or Lean file changes, and the
`-jN` of a build reaches neither a configure command nor a compile command,
so no prepared input and no row of any route can move.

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

## Predicted figures

* **Prepare.** The probe timed the base prepare at 44.8 s, of which the two
  `-j2` builds are 9.7 s. At the host default (32 jobs) those builds fall to
  about 3 s and the whole prepare to about 38 s (about 15 %). The two CMake
  configures (33.6 s) are untouched, so 8, 16 and 32 jobs differ by a few
  seconds at most. The change matters little next to the audit.
* **Prepared outputs.** `compile_commands.json` (both), the generated inputs
  and every step record are byte-identical base vs tip apart from the build
  argv's `-jN`, the new `prepare.json` `build_jobs` field, the command line,
  and digests of the records those change.
* **Audit wall time** (`current --monkey-linked`, opt-in providers, 16 jobs):
  40-60 minutes. Ranked costs: unit analysis (the loaded-contract phase plus,
  if a body refutes its own declaration, the refutation-table phase) above
  85 %; the member-facts pre-pass 2-5 %; provider/contract loading under 2 %;
  composition and report writing under 5 %. Clang preparation is a small
  share of unit time.
* **Critical path.** The slowest unit alone takes at least 20 % of the wall
  time at 16 jobs, so 16 → 24 jobs gains under 10 % and 8 → 16 jobs under
  35 %.
* **Checkpoint reuse.** A `--checkpoint-dir DIR --resume` run with unchanged
  inputs reuses every group and takes under 10 % of the fresh run's wall time.
* **Identity.** Every report artifact is byte-identical across job counts and
  between the checkpointed and fresh runs, apart from wall-clock and job-count
  fields of the invocation record.
