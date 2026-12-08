#!/bin/sh
# system_refs.sh -- calls of the nine row-52 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(flb_gzip_compress|flb_parser_do|flb_regex_parse|flb_strptime|flb_parser_decoder_do|flb_decompress|flb_decompression_context_create|flb_zstd_compress|flb_decompression_context_get_append_buffer)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
