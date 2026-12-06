#!/bin/sh
# system_refs.sh -- calls of the thirteen candidates in each fluent-bit-system
# unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(flb_output_net_default|cfl_atomic_store|cfl_atomic_load|cfl_atomic_compare_exchange|flb_input_instance_exit|flb_input_pause|flb_output_new|flb_filter_new|cfl_list_init|cfl_hash_64bits_reset|cfl_hash_64bits_update|cfl_hash_64bits_digest|cfl_arena_create_with_options)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
