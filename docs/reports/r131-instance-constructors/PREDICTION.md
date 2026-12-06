# R131-INSTANCE-CONSTRUCTORS prediction

Written after the probe (`cfc0fc5ce`), before the semantic commit. Base
`79563be2f`. A prediction, not a measurement.

The card declares `flb_custom_new` through the landed `InstanceRegistry`
trait (`{ list = customs; teardown = flb_custom_exit; }`) and converts the
landed, review-held `flb_input_new` to the trait form
(`{ owner_keeper = processor; }`). `flb_output_new` and `flb_filter_new` are
unchanged. Each binding lowers (C04.23.4) to `config` borrowed, `data`
borrowed and `resource_retained_by(data, config)`, the result
`resource_return_interior(config, nullable)`, and the registration trace.
Rule 12t decides the retention with its existing table.

Expected at the callers at `046accf6` (probe, `run/probe-call-sites.txt`):

- **`flb_custom_new`** (3 calls, all with NULL data: `src/flb_config.c`,
  `src/flb_help.c`, `src/fluent-bit.c`). Before, an uncontracted call; after,
  the retention discharges and the call is accepted with a derived result.
  Each calling function has other open reasons, so it keeps its verdict.
  `src/fluent-bit.c` is a gateway Unknown on this route (`-fPIE`).
- **`flb_input_new`** (12 calls). Before, every call was held
  `awaiting-human-review` (the declaration was withheld). After, the lowered
  clauses apply:
  - NULL / 0 data (`flb_config.c`, `flb_help.c`, `fluent-bit.c`,
    `flb_chunk_trace.c`, `flb_sp_stream.c`, `calyptia.c` x2, `rewrite_tag.c`,
    `log_to_metrics.c`): the retention discharges. A caller whose only open
    reason was the hold may leave Pending, for its other reasons (Unknown) or,
    if it has none, for Safe; a caller with other reasons keeps its verdict.
  - `flb_lib.c` `flb_input` (data a caller formal, owner `ctx->config`):
    `retention-undecided`, so Pending -> Unknown (R130's prediction).
  - `flb_storage.c:744` (`cio`, owner the caller formal `ctx`): refused
    (`retention-undecided`; its NULL arm also releases `cio`); never Unsafe.
  - `ml.c:122` (`emitter_data`, owner the member path `ctx->config`):
    `retention-undecided`.
- **`flb_output_new` / `flb_filter_new`** callers: no change.
- The four definitions keep their own body verdicts.

```measure-prediction
route system
none
```

On the parity selection (R130-INSTANCE-TRAIT's nine files plus every unit
that defines or calls `flb_custom_new` or `flb_input_new`: 16 files, every
configuration), verdicts may move only in functions that call
`flb_custom_new` or `flb_input_new`, and only Pending -> Unknown, Pending ->
Safe, or not at all. Review-hold counters fall by `flb_input_new`'s held call
sites. Any other movement is a stop.
