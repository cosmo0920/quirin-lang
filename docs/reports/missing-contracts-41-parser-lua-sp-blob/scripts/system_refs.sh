#!/bin/sh
# system_refs.sh -- for each fluent-bit-system unit: occurrences of any of the
# twelve row-41 candidates (first number), then of the wider families
# flb_sp_ / flb_lua / flb_parser_ / flb_blob_db_ (second number), with the
# family lines listed.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
CAND='flb_sp_aggregate_node_destroy|flb_lua_tompack|flb_parser_decoder_list_destroy|flb_blob_db_unlock|flb_lua_pushmsgpack|flb_sp_cmd_stream_prop_get|flb_sp_cmd_destroy|flb_blob_db_file_set_aborted_state|flb_blob_db_file_fetch_part_count|flb_luajit_destroy|flb_parser_tm2time_parser|flb_parser_time_lookup'
FAM='flb_sp_|flb_lua|flb_parser_|flb_blob_db_'
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s %s\n' "$f" "$(grep -cE "\\b($CAND)\\b" $S/$f)" "$(grep -cE "$FAM" $S/$f)"
  grep -nE "$FAM" $S/$f | sed 's/^/    /' | cut -c1-110
done
