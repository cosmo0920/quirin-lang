# R130-FLB-NEW-PENDING prediction

Written after the probe (`97f761054`), before the semantic commit. Base
`9e1ef771a`. A prediction, not a measurement.

The card adds one provider module,
`quirin-provider-fluent-bit:fluent_bit/output_filter_instance.qv`, declaring
`flb_output_new` and `flb_filter_new` on the shape of the landed
`flb_input_new`: `config` and `data` borrowed under
`resource_review_pending(..., rewrite_before_acceptance)` (retained, rule
10j), the name argument and the scalar borrowed, and the result
`resource_return_interior(config, nullable)` under `resource_review_pending`.
Each declaration names `fluent_bit/null_deref.qv` with `quant #view_of`. No
analyser code changes.

A held clause discharges nothing and accuses nothing (C06.1): a call site that
applies it is held `awaiting-human-review`, which caps a row at Pending and
never yields Safe or Unsafe. The probe's base run
([run/base-callers.jsonl](run/base-callers.jsonl)) shows every calling
function Unknown with other open reasons (unsupported operations, unresolved
aliases, other uncontracted callees), and the two definitions Unsafe
(`flb_output_new`, provisional) and Unknown (`flb_filter_new`) from their own
bodies. Because a held declaration is not used as a premise for the body, and
each caller keeps another non-hold reason, no row is predicted to move:

```measure-prediction
route system
none
```

The same is predicted for the card's parity selection (the nine defining and
calling units at `046accf6`): every unit and function verdict identical. The
report's declaration counters (pinned contracts, review-hold declarations and
markers, held call sites) are expected to grow by construction; they are not
verdicts. If any verdict moves, the card stops without landing the change.
