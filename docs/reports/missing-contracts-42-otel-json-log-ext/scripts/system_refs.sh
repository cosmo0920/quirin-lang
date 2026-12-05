#!/bin/sh
# system_refs.sh -- occurrences of any row-42 candidate in each
# fluent-bit-system unit.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
RE='flb_otel_utils_find_map_entry_by_key|flb_log_metrics_destroy|flb_otel_utils_json_payload_append_converted_value|flb_opentelemetry_logs_json_cfl_destroy|flb_otel_utils_clone_kvlist_from_otlp_json_array|flb_otel_utils_json_payload_get_wrapped_value|flb_json_mut_obj_add_int|flb_log_cache_destroy'
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cE "\\b($RE)\\b" $S/$f)"
done
