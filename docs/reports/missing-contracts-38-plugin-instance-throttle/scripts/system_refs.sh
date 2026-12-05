#!/bin/sh
# system_refs.sh -- calls of the ten row-38 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(flb_input_collector_start|flb_filter_instance_destroy|flb_output_throttle_snapshot|flb_output_throttle_admit|flb_custom_instance_destroy|flb_output_throttle_metrics_update|flb_input_chunk_append_raw|flb_input_name_exists|flb_input_instance_init|flb_processor_instance_get_property)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
