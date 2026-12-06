# R131-CONST-REFINES-MUT prediction

Written after the probe, before the semantic commit. Base `79563be2f`. A
prediction, not a measurement.

The card adds built-in type targets for custody traits with a closed,
Lean-witnessed refinement prelude (contract specification C04.23.6), wires
the lifecycle-profiles relation of `contract_views.rs` to an enabled
`RefinesView` derivation, and projects `cio_chunk_is_locked` in
`chunkio/resource_lifecycle.qv` (`ch: ptr<mut, u8>`, `quant #view_of
chunkio/lock_state.qv`, `quant #via RefinesView;`, borrows `ch`, no custody
result). `lock_state.qv` keeps its `const`, so the chunk-source certificate
and the two tests R130-CIO-MODELS named cannot move. A module or declaration
that enables nothing loads and checks exactly as before.

Probe ([run/probe.txt](run/probe.txt)): the body is `return ch->lock;` at all
four revisions. The production callers are `input_chunk_get`
(`src/flb_input_chunk.c:2801` at `1a9b0d532`, `:2862` at `046accf6`) and
`cio_chunk_tx_begin` (`lib/chunkio/src/cio_chunk.c:530` / `:431`). On the
base standard route at `046accf6` (base half re-run on this base:
byte-identical to R130-CONST-REFINES-MUT's base summary) `input_chunk_get`
is Unknown for many other reasons, and `cio_chunk_tx_begin` is already Safe
through the in-unit summary of the callee. A borrow-only declaration cannot
release, retain or return custody, so no row can become Unsafe, and the
other blockers keep `input_chunk_get` Unknown (its blocker reason may
change). Of the eight fluent-bit-system units only `src/flb_input_chunk.c`
calls the function:

```measure-prediction
route system
none
```

Behaviour parity is measured, not predicted: the standard `current` route on
R130-CIO-MODELS's four `046accf6` units, base and change, and the tests that
load the model or the view relation. Any moved verdict other than
`input_chunk_get`'s blocker reason stops the change.
