# MISSING-CONTRACTS-35-MP-COBJ-PACK-EXT prediction

Written after the probe (`f1cc4ce56`), before the semantic commit. Base
`27f1d9c55`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/mp_cobj_pack_ext.qv`, with
seven `resource_contract_v1` declarations
(`flb_mp_chunk_cobj_count_log_records`, `flb_pack_to_json_format_type`,
`flb_pack_to_json_date_type`, `flb_pack_time_now`, `flb_msgpack_to_json`,
`flb_mp_accessor_destroy`, `flb_pack_print`) and changes no analyser code.
`flb_mp_chunk_cobj_record_destroy` and `flb_mp_chunk_cobj_create` are omitted
fail-closed. A declaration can only change a row that calls one of these
functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): the call sites are in
`src/flb_processor.c`, `src/flb_mp.c`, `src/flb_chunk_trace.c`,
`src/flb_router_condition.c`, `src/aws/flb_aws_aggregation.c`,
`src/multiline/`, `src/stream_processor/flb_sp.c`, `src/opentelemetry/` and
output/input/processor plugins. None of the eight fluent-bit-system units
(`in_storage_backlog/sb.c`, `flb_input_chunk.c`, `flb_storage.c`,
`flb_task.c`, `flb_engine.c`, `flb_engine_dispatch.c`, `flb_scheduler.c`,
`flb_output.c`) calls any of the nine candidates. So no system row can move:

```measure-prediction
route system
none
```

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where a calling unit is selected, a caller row blocked only by one
of the seven calls could move Unknown -> Safe; `flb_mp_accessor_destroy` is a
release, so a row could also move to Unsafe only through a validated
use-after-release or double release of an accessor.
