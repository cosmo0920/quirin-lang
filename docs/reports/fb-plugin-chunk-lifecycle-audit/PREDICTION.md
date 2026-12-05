# FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT: prediction

Frozen before any semantic change was committed. Base `99e33064a`. The
path-gap measurement runs on a binary built from the base tree alone
(`git archive 99e33064a`, its own target directory), so a drafted, uncommitted
change cannot reach it.

## What can move

The planned change touches only the `--function-linker` execution mode of
`quirin-audit current`: its Stage 1 worker analyses a unit through the
standard route's per-unit projection and floors the linked verdicts by the
published row (rule 110), the route computes the lexical `10p`/`10q` census
once and hands its facts to the workers, refuses the opt-in selections it does
not publish, refuses a unit the standard route refuses before analysis, and
reruns every unit under the refutation table when a body refutes its
declaration. The standard, checkpoint, library-scoped, pinned and no-build
routes run the same code as before: the projection gains an observer called
with the analysis result and ignored there, and `RunSyncFacts` gains serde
derives. No analyser, rule kernel, contract, profile, provider or Lean file
changes, so no row of a measured route can move.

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

## Predicted figures on the measured selection (not a `measure` route)

The selection is `src/flb_input_chunk.c`, `src/flb_input.c`,
`src/flb_filter.c`, `src/flb_output.c`, `src/flb_task.c`,
`src/flb_engine_dispatch.c`, `plugins/in_tail/tail.c` (library `fluent_bit`)
and `lib/chunkio/src/cio_chunk.c` (library `chunkio`) at `1a9b0d532`.

* **Before (base binary).** At least one unit row and several function rows
  on which the linker route is *better* than the standard route
  (`linker_better`): the linker admits each function's analysis status with no
  enumeration gate, no certificate recheck and no run fold, and a unit whose
  analysis is refused falls back to a token-only re-analysis without headers.
  Where the standard route analyses a unit under several compile
  configurations, the base linker may refuse the run outright (two units with
  one label are a duplicate in its link plan).
* **After.** `linker_better = 0` on units and functions. Every other row is
  `same`, except (a) functions resting on a member-invoking or result-state
  declaration, which the linker floors at `Unknown` where the standard route's
  run closure may keep them (`linker_worse`, expected 0-5 functions) and
  (b) data-only units, `Unknown` on the linker against `data_only` on the
  standard route (`linker_unpublished`/no verdict either way).
* **Cost.** Stage 1 runs the projection once per unit in place of the bare
  analysis, so its unit time is within 10 % of the base worker's; the lexical
  census adds the standard route's `10p`/`10q` pre-pass time once per run.
