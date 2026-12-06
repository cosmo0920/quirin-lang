# MISSING-CONTRACTS-44-CMETRICS-REMAINDER prediction

Written after the probe (`b38e63599`), before the semantic commit. Base
`10716d0c9`. A prediction, not a measurement.

The card adds one provider module, `cmetrics/resource_codec_setters.qv`, with
thirteen `resource_contract_v1` declarations: `cmt_decode_opentelemetry_destroy`
(new, no detailed model) and twelve `resource_view` projections carrying
`quant #view_of`: eight of `cmetrics/metric_setters.qv`
(`cmt_metric_set_exp_hist_count`, `cmt_metric_set_exp_hist_sum`,
`cmt_metric_hist_count_set`, `cmt_metric_hist_sum_set`, `cmt_metric_hist_set`,
`cmt_summary_quantile_set`, `cmt_summary_sum_set`, `cmt_summary_count_set`) and
four of `cmetrics/typed_setters.qv` (`cmt_untyped_set`,
`cmt_histogram_set_default`, `cmt_summary_set_default`,
`cmt_exp_histogram_set_default`). Every declaration borrows every argument and
returns no custody. `cmt_decode_opentelemetry_create` and `cmt_histogram_create`
are omitted fail-closed. It changes no analyser code. A declaration can only
change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): of the eight
fluent-bit-system units only `src/flb_output.c` calls a candidate, and only
`cmt_histogram_create` (`:2229`, `:2245`), which stays omitted. No declared
function is called by a system unit, so no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where its selection reads a calling unit
(`src/opentelemetry/flb_opentelemetry_metrics.c`, `src/wasm/sdk.c`,
`plugins/processor_fts/fts_metrics.c`, `plugins/processor_fts/fts_metric_window.c`,
`plugins/in_opentelemetry/opentelemetry_prot.c`,
`plugins/processor_cumulative_to_delta/cumulative_to_delta_core.c`,
`plugins/in_node_exporter_metrics/ne_vmstat_linux.c`,
`plugins/in_event_type/event_type.c`, and the CMetrics library units that call
the setters), a caller row blocked only by one of these calls could move
Unknown -> Safe. None of the declarations releases or returns a tracked
resource, so none can add a leak or double-free candidate. The callers of
`cmt_decode_opentelemetry_destroy` also call the omitted
`cmt_decode_opentelemetry_create` or `flb_opentelemetry_metrics_json_to_cmt`,
so their rows keep that blocker.
