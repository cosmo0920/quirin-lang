#!/bin/sh
# count.sh -- static call sites (calls/files) of the nine row-35 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then where each is defined and any
# macro or static inline of the same name.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
for f in flb_mp_chunk_cobj_count_log_records flb_mp_chunk_cobj_record_destroy flb_pack_to_json_format_type flb_pack_to_json_date_type flb_pack_time_now flb_mp_chunk_cobj_create flb_msgpack_to_json flb_mp_accessor_destroy flb_pack_print; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int|struct flb_mp_chunk_cobj \\*|struct flb_mp_accessor \\*)[ ]*$f" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
  echo "  defined: $(grep -rnE "^(void|int|struct [a-z_]+ \\*)[ ]*$f\\(" $S/src --include=*.c | sed "s|$S/||" | cut -d: -f1,2)"
done
echo "macros/static inlines:"
grep -rnE "define (flb_mp_chunk_cobj_count_log_records|flb_mp_chunk_cobj_record_destroy|flb_pack_to_json_format_type|flb_pack_to_json_date_type|flb_pack_time_now|flb_mp_chunk_cobj_create|flb_msgpack_to_json|flb_mp_accessor_destroy|flb_pack_print)\\b|static inline.*(flb_mp_chunk_cobj_count_log_records|flb_mp_chunk_cobj_record_destroy|flb_pack_to_json_format_type|flb_pack_to_json_date_type|flb_pack_time_now|flb_mp_chunk_cobj_create|flb_msgpack_to_json|flb_mp_accessor_destroy|flb_pack_print)\\(" $S/include $S/src $S/plugins
echo "end"
rm -f "$T"
