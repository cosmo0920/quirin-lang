# MISSING-CONTRACTS-42-OTEL-JSON-LOG-EXT prediction

Written after the probe (`581ed0208`), before the semantic commit. Base
`10716d0c9`. A prediction, not a measurement.

The card adds two provider modules, one per Fluent Bit source directory
(`fluent_bit/otel_json_log_ext.qv` for `src/flb_log.c` and `src/flb_json.c`,
`fluent_bit/opentelemetry/otel_json_log_ext.qv` for `src/opentelemetry/`),
with `resource_contract_v1` declarations for the sound remainder of the
row-42 candidates (planned: all eight, `flb_log_cache_destroy`,
`flb_log_metrics_destroy`, `flb_json_mut_obj_add_int`,
`flb_otel_utils_find_map_entry_by_key`,
`flb_otel_utils_json_payload_get_wrapped_value`,
`flb_otel_utils_json_payload_append_converted_value`,
`flb_otel_utils_clone_kvlist_from_otlp_json_array`,
`flb_opentelemetry_logs_json_cfl_destroy`), and changes no analyser code. A
declaration can only change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): the call sites are in
`src/flb_log.c`, `src/flb_worker.c`, `src/opentelemetry/*.c`,
`plugins/in_opentelemetry/opentelemetry_logs.c` and
`plugins/out_opentelemetry/opentelemetry_logs.c`. None of the eight
fluent-bit-system units names any row-42 candidate. So no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where a calling unit is read, a caller row blocked only by one of
the declared calls could move Unknown -> Safe. The out slot of
`flb_otel_utils_json_payload_get_wrapped_value` is declared derived from
`wrapper` (C04.16), so a caller release of the delivered pointer refuses
(Unknown), never accuses. No row can move to Unsafe except through a
validated misuse of the three releases (`flb_log_cache_destroy`,
`flb_log_metrics_destroy`, `flb_opentelemetry_logs_json_cfl_destroy`).
