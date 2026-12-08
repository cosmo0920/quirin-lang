#!/bin/sh
# system_refs.sh -- calls of the ten row-56 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(cfl_variant_create_from_kvlist|cfl_variant_create_from_array|cfl_variant_create_from_bytes|cfl_kvlist_create_like|cfl_kvlist_insert_kvlist_s|cfl_arena_options_init|cfl_sds_increase|cfl_kvlist_contains|cfl_kvlist_fetch_s|cfl_sds_avail)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
