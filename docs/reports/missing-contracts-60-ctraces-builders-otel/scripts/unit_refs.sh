#!/bin/sh
# unit_refs.sh -- for each r128 lifecycle-census unit and each r129
# fluent-bit-system unit, the call sites of each row-60 candidate (comment
# lines excluded), as line numbers; then the same for the calling units.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="ctr_encode_opentelemetry_destroy ctr_resource_span_set_schema_url ctr_scope_span_create ctr_encode_opentelemetry_create ctr_instrumentation_scope_create ctr_resource_span_create ctr_resource_span_get_resource ctr_scope_span_set_instrumentation_scope ctr_span_set_attribute_string ctr_id_create_random ctr_instrumentation_scope_destroy"
scan() {
  for u in "$@"; do
    echo "== $u"
    for f in $NAMES; do
      l=$(grep -nP "\\b$f\\s*\\(" $S/$u | grep -vE "^[0-9]+:\\s*(\\*|//)" | cut -d: -f1 | tr '\n' ' ')
      [ -n "$l" ] && echo "  $f: $l"
    done
  done
}
echo "# census units (r128 FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT selection)"
scan src/flb_input_chunk.c src/flb_input.c src/flb_filter.c src/flb_output.c src/flb_task.c src/flb_engine_dispatch.c plugins/in_tail/tail.c lib/chunkio/src/cio_chunk.c
echo "# system units (r129 system_refs.sh set)"
scan plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c
echo "# the calling units"
scan src/opentelemetry/flb_opentelemetry_traces.c src/opentelemetry/flb_opentelemetry_otlp_proto.c plugins/in_event_type/event_type.c plugins/processor_sampling/sampling_tail.c plugins/processor_content_modifier/cm_traces.c plugins/processor_fts/fts_traces.c plugins/out_vivo_exporter/vivo_otlp.c plugins/out_opentelemetry/opentelemetry.c
exit 0
