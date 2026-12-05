#!/bin/sh
# system_refs.sh -- calls of the eleven row-40 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(flb_unescape_string|flb_crypto_cleanup|flb_utils_timer_consume|flb_crypto_sign_simple|flb_hmac_simple|flb_hash_simple_batch|flb_utils_split_free_entry|flb_sds_list_destroy_str_array|flb_utils_uuid_v4_gen|flb_time_msleep|flb_time_diff)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
