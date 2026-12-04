#!/bin/sh
# system_refs.sh -- calls of each row-35 candidate in each fluent-bit-system unit.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cE '\b(flb_mp_chunk_cobj_count_log_records|flb_mp_chunk_cobj_record_destroy|flb_pack_to_json_format_type|flb_pack_to_json_date_type|flb_pack_time_now|flb_mp_chunk_cobj_create|flb_msgpack_to_json|flb_mp_accessor_destroy|flb_pack_print)\s*\(' $S/$f)"
done
