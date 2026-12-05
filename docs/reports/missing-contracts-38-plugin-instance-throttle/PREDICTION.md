# MISSING-CONTRACTS-38-PLUGIN-INSTANCE-THROTTLE prediction

Written after the probe (`64caafe9b`), before the semantic commit. Base
`99e33064a`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/plugin_instance_throttle.qv`,
with `resource_contract_v1` declarations for seven of the ten row-38
candidates (`flb_filter_instance_destroy`, `flb_custom_instance_destroy`,
`flb_output_throttle_snapshot`, `flb_output_throttle_admit`,
`flb_output_throttle_metrics_update`, `flb_input_name_exists`,
`flb_processor_instance_get_property`) and omits three fail-closed
(`flb_input_collector_start`, `flb_input_instance_init`,
`flb_input_chunk_append_raw`). It changes no analyser code. A declaration can
only change a row that calls one of the seven.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): unlike the earlier
rows, three fluent-bit-system units call declared candidates:
`src/flb_output.c` (`flb_output_throttle_complete`,
`output_throttle_wakeup_callback`, `flb_output_throttle_wakeup_schedule`,
`flb_output_throttle_wakeup_scan`, `flb_output_throttle_metrics_update`,
`flb_output_task_queue_flush_one`, `flb_output_task_flush`,
`flb_output_instance_destroy`), `src/flb_engine.c` (`handle_output_event`,
`flb_engine_start`) and `src/flb_engine_dispatch.c`
(`flb_engine_dispatch_retry`, `tasks_start`). The `src/flb_input_chunk.c` hit
is the omitted `flb_input_chunk_append_raw`'s own definition.

Every one of those callers except one also calls a function no provider
declares: `flb_output_throttle_publish` / `flb_output_throttle_success`
(`flb_output_throttle_complete`), `flb_sched_timer_cb_create`
(`flb_output_throttle_wakeup_schedule`), `flb_task_retry_get` /
`flb_task_route_resume` (`output_throttle_wakeup_callback`, and through it
`flb_output_throttle_wakeup_scan`), and the large engine / dispatch / flush
bodies, each with many other undeclared calls. Those rows cannot move on this
card alone.

The one exception is `flb_output_throttle_metrics_update` itself
(`src/flb_output.c:294-347`): its callees are `flb_output_throttle_snapshot`
(declared here), `cfl_time_now` (`cfl/time.qv`), `flb_output_name`
(`fluent_bit/retry_lifecycle.qv`, `null_deref.qv`), `cmt_counter_add`,
`cmt_gauge_set` and `cmt_counter_set` (`cmetrics/resource_metrics.qv`). If
its row is Unknown only for the undeclared snapshot call, it moves to Safe.
Whether the compound-literal label arrays it passes to the cmetrics calls, or
anything else in the body, keep it Unknown is not known without the
measurement, so this is the predicted move, falsifiable:

```measure-prediction
route system
move flb_output.c::flb_output_throttle_metrics_update Unknown -> Safe
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Its selection decides whether any calling plugin or core unit is
read; where one is, a caller row blocked only by one of these calls could
move Unknown -> Safe. The two instance destroys release their formal, so a
caller that uses the instance afterwards, or releases it twice, can expose a
provisional `Unsafe`; a caller holding the instance as borrowed from a
registry refuses (`Unknown`), never accuses.
