# MISSING-CONTRACTS-34-LOG-EVENT-GROUPS prediction

Written after the probe (`6f70cd8ac`), before the semantic commit. Base
`27f1d9c55`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/log_event_groups.qv`, with nine
`resource_contract_v1` declarations (`flb_log_event_encoder_get_error_description`,
`flb_log_event_decoder_get_error_description`,
`flb_log_event_encoder_reset_record`, `flb_log_event_encoder_dynamic_field_flush`,
`flb_log_event_decoder_decode_timestamp`, `flb_log_event_encoder_group_init`,
`flb_log_event_encoder_group_header_end`, `flb_log_event_encoder_group_end`,
`flb_log_event_encoder_append_string`) and changes no analyser code;
`flb_log_event_decoder_create` and
`flb_log_event_encoder_dynamic_field_scope_leave` are omitted. A declaration
can only change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): every call site is in
the four log-event units of `src/`, `src/flb_mp.c`, `src/flb_processor.c`,
`src/flb_router_condition.c`, three `src/opentelemetry/` units, or eleven
plugin units (`filter_alter_size`, `filter_lua`, `filter_rewrite_tag`,
`filter_sysinfo`, `in_blob`, `in_forward` ×2, `in_lib`, `out_opentelemetry`,
`out_vivo_exporter`, `processor_fts`). None of the eight fluent-bit-system
units names any of the eleven candidates. So no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where a calling unit is read, a caller row blocked only by one of
the nine declared calls could move Unknown -> Safe; none of the nine returns
custody (two return static strings, seven return a status), so none can expose
a leak or move a row to Unsafe.
