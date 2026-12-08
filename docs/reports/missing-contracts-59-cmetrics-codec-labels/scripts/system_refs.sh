#!/bin/sh
# system_refs.sh -- calls of the ten row-59 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(cmt_encode_text_create|cmt_encode_text_destroy|cmt_label_add|cmt_encode_opentelemetry_create|cmt_gauge_get_val|cmt_encode_msgpack_create|cmt_encode_opentelemetry_destroy|cmt_histogram_buckets_create_size|cmt_counter_get_val|cmt_decode_prometheus_create)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
