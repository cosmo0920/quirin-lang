#!/bin/sh
# count.sh -- static call sites (calls/files) of the twelve row-41 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then any macro or static inline, the
# definitions, and whether each defining unit is in the Linux compile database.
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
S=$P/fluent-bit-clang-source
NAMES="flb_sp_aggregate_node_destroy flb_lua_tompack flb_parser_decoder_list_destroy flb_blob_db_unlock flb_lua_pushmsgpack flb_sp_cmd_stream_prop_get flb_sp_cmd_destroy flb_blob_db_file_set_aborted_state flb_blob_db_file_fetch_part_count flb_luajit_destroy flb_parser_tm2time_parser flb_parser_time_lookup"
ALT=$(echo $NAMES | tr ' ' '|')
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c --include=*.y "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int|time_t|const char) " > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
echo "macros / static inlines:"
grep -rnE "define ($ALT)\\b|static inline.*\\b($ALT)\\b" $S/include $S/src $S/plugins | sed "s|$S/||"
echo "definitions:"
grep -rnE "^[a-z].*\\b($ALT)\\s*\\(" $S/src | sed "s|$S/||"
echo "defining units in compile_commands.json:"
for u in src/flb_parser.c src/flb_parser_decoder.c src/flb_lua.c src/flb_luajit.c src/flb_blob_db.c src/stream_processor/flb_sp.c src/stream_processor/parser/flb_sp_parser.c; do
  printf '%s %s\n' "$u" "$(grep -c "\"file\": \"$S/$u\"" $P/fluent-bit-clang-production/compile_commands.json)"
done
echo "build options (CMakeCache.txt):"
grep -E "^FLB_(LUAJIT|SQLDB|STREAM_PROCESSOR):" $P/fluent-bit-clang-production/CMakeCache.txt
rm -f "$T"
