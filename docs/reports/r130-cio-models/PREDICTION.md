# R130-CIO-MODELS prediction

Written after the probe, before the semantic commit. Base `9e1ef771a`. A
prediction, not a measurement.

The card corrects two ChunkIO models to their C signatures and adds their
`resource_view` projections to `chunkio/resource_lifecycle.qv`:
`cio_chunk_delete(ctx, st, name)` in `chunkio/chunk_destructor.qv` (it had one
`chunk` parameter) and `cio_chunk_is_locked`'s chunk `borrow<'call, mut,
Chunk>` in `chunkio/lock_state.qv` (it was `const`). The projections borrow
every argument and return no custody; `cio_chunk_delete`'s also declares the
`cio_options.log_cb` member invocation its log path reaches. No analyser
code changes.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/base-summary.json](run/base-summary.json)): at `046accf6` the callers are
`input_chunk_get` (`src/flb_input_chunk.c:2862`, both configurations),
`cio_chunk_tx_begin` (`lib/chunkio/src/cio_chunk.c:431`) and
`cio_scan_stream_files` (`lib/chunkio/src/cio_scan.c:115`). On the base
standard route `input_chunk_get` and `cio_scan_stream_files` are Unknown for
many other reasons (uncontracted `flb_input_chunk_destroy_corrupted`,
`flb_input_chunk_create`, `readdir`; indirect accesses; unresolved aliases),
and `cio_chunk_tx_begin` is already Safe through the in-unit summary of
`cio_chunk_is_locked`. A borrow-only declaration cannot release, retain or
return custody, so no row can become Unsafe, and the other blockers keep the
two Unknown rows Unknown. Of the eight fluent-bit-system units only
`src/flb_input_chunk.c` calls either function:

```measure-prediction
route system
none
```

Behaviour parity is measured, not predicted: the standard `current` route on
the four units above, base and change, same binary and database, and the tests
that load the two models. Any moved verdict stops the change.
