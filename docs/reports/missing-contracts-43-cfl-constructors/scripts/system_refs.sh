#!/bin/sh
# system_refs.sh -- calls of the ten row-43 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(cfl_array_resizable|cfl_variant_create_from_null|cfl_sds_alloc|cfl_variant_create_from_bytes_in|cfl_kvlist_create_in|cfl_object_create|cfl_variant_create_from_null_in|cfl_variant_create_from_bool_in|cfl_variant_create_from_double_in|cfl_array_create_in)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
