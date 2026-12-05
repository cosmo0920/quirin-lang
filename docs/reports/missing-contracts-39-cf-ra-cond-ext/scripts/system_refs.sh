#!/bin/sh
# system_refs.sh -- occurrences of any row-39 candidate in each
# fluent-bit-system unit.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
RE='flb_upstream_queue_get|flb_ra_parser_destroy|flb_cf_create_from_file|flb_cf_key_translate|flb_cfl_ra_destroy|flb_condition_evaluate|flb_cf_create|flb_cf_group_create'
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cE "\\b($RE)\\b" $S/$f)"
done
