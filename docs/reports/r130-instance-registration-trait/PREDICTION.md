# R130-INSTANCE-TRAIT prediction

Written after the probe (`72341567a`), before the semantic commit. Base
`9e1ef771a`. A prediction, not a measurement.

The card adds custody traits (contract specification C04.23): a `trait`
refining the built-in `resource_registration` capability, per-function
`impl`s with sealed defaults and `quant #overwritable` overrides, and
`quant #via TRAIT;`, which the loader elaborates into plain resource v1
clauses plus a registration trace. It declares `flb_output_new` and
`flb_filter_new` through one `InstanceRegistry` trait. For each:

- `config` is borrowed. The instance and its processor keep their own owner,
  which they cannot outlive.
- `data` is borrowed and `resource_retained_by(data, config)`.
- The result is `resource_return_interior(config, nullable)`.

The gateway decides the retention with the existing rule 12t table. Only the
holder's description changes: it now carries the registration trace.

Expected at the callers at `046accf6` (R130-FLB-NEW-PENDING's table, re-verified
by the probe):

- `NULL` / `0` data (`flb_config.c`, `flb_processor.c`, `flb_help.c`,
  `fluent-bit.c`). The retention discharges, and the call is accepted with a
  derived result. Each calling function already had other open reasons in
  R130-FLB-NEW-PENDING's base run, so each stays Unknown.
- `flb_output` / `flb_filter` (`src/flb_lib.c`). The holder actual is
  `ctx->config`, which is not a tracked holder, and `data` is a caller
  formal. So the call refuses as `retention-undecided`, and both stay
  Unknown. The previous card's Unknown -> Pending does not recur, because
  nothing is held for review.
- `trace_chunk_pipeline_thread` and `setup_cloud_output`. The holder is a
  member path or a formal, so the call refuses as `retention-undecided` and
  both stay Unknown.
- The two definitions keep their own body verdicts.

```measure-prediction
route system
none
```

On the parity selection (the nine defining and calling units, 16
configurations), every unit and function verdict is predicted identical. Unit
reason texts may change at the call sites, because the reasons move from the
uncontracted call to retention or other reasons. Declaration counters (pinned
contracts, retaining declarations) grow by construction. A verdict that moves
outside the two functions' call sites is a stop. A verdict that moves at a
call site is accepted by the user's decision, but each one is listed.
