# MISSING-CONTRACTS-CHUNKIO-PROJECTIONS prediction

Written after the probe (`30a23de9e`), before the semantic commit. Base
`10716d0c9`. A prediction, not a measurement.

The card adds one provider module, `chunkio/resource_lifecycle.qv`, with six
`resource_contract_v1` projections, each carrying `quant #view_of` its
existing model: `cio_memfs_close` (`chunkio/memory_backend.qv`),
`cio_chunk_is_locked` (`chunkio/lock_state.qv`) and the four
`cio_chunk_counter_total_{add,sub,up_add,up_sub}` (`chunkio/counters.qv`).
Every one borrows every argument and returns no custody. `cio_chunk_delete`
and `cio_stream_delete` are omitted fail-closed. No analyser code changes.
A declaration can only change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt)): of the eight
fluent-bit-system units only `src/flb_input_chunk.c` calls a candidate, once:
`cio_chunk_is_locked(ic->chunk)` inside the static `input_chunk_get`. The
lifecycle census records `input_chunk_get` as blocked by its own body (class
c, 0 of 9 legs); it keeps the undeclared callee
`flb_input_chunk_destroy_corrupted` (census row C7, "not modelled"), so
removing the `cio_chunk_is_locked` blocker cannot make it Safe, and a
borrow-only declaration cannot make it Unsafe. No system row can move:

```measure-prediction
route system
none
```

Elsewhere (not measured by this card; the integrator measures the batch once,
and the pinned corpus route cannot run on this host): every other call site
is inside ChunkIO. In the vendored pinned corpus units (`66910c10` bytes),
`cio_chunk.c` calls `cio_chunk_counter_total_add` (`cio_chunk_open`),
`cio_memfs_close` and `cio_chunk_counter_total_sub` (`cio_chunk_close`) and
`cio_chunk_is_locked` (`cio_chunk_tx_begin`). A row there blocked only by one
of these calls could move Unknown -> Safe; none can move to Unsafe, since no
declaration releases, retains or returns custody. `cio_file.c` (the
`counter_total_up_*` callers) is not a corpus unit.
