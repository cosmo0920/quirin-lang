# MISSING-CONTRACTS-46-OVERLAP-PROJECTIONS prediction

Written after the probe (`e0bd0347c`), before the semantic commit. Base
`10716d0c9`. A prediction, not a measurement.

The card adds two provider modules of `resource_contract_v1` projections, each
declaration carrying `quant #view_of` its existing non-`resource_view` model:
`quirin-provider-fluent-bit:fluent_bit/overlap_projections.qv`
(`flb_output_net_default`, view of `fluent_bit/null_deref.qv`) and
`quirin-provider-cfl:cfl/overlap_projections.qv` (`cfl_atomic_store`,
`cfl_atomic_load`, `cfl_atomic_compare_exchange`, views of `cfl/atomic.qv`).
Every declaration borrows every argument and returns no custody. The other
nine candidates are omitted fail-closed (see the report). No analyser code
changes. A declaration can only change a row that calls one of these
functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): of the eight
fluent-bit-system units, three name a candidate:

- `src/flb_output.c` holds the definitions of `flb_output_net_default`
  (`:1828`) and `flb_output_new` (`:1221`) and calls neither. A declaration
  of a callee does not by itself change the verdict of the callee's own body,
  and `flb_output_new` stays undeclared.
- `src/flb_input_chunk.c` calls `flb_input_pause` (`:2997`, `:3032`), which
  stays undeclared (plugin pause callback).
- `src/flb_scheduler.c` calls `cfl_list_init` (`:764`, `:765`), a header
  `static inline`, which stays undeclared.

No system unit calls a declared candidate (the atomics are called only from
plugins and the bundled libraries), so no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where its selection reads a calling unit, a caller row blocked
only by one of the four declared calls could move Unknown -> Safe:
`flb_output_net_default` is called by 23 output plugin units (each from its
`cb_init`, which keeps other uncontracted callees), and the atomics by
`src/flb_output_thread.c`, `src/flb_downstream_worker.c`,
`src/http_server/flb_http_server.c` and five plugin units (probe). A borrow-only declaration
adds no leak or double-free candidate, so no row is predicted to move to
Unsafe.
