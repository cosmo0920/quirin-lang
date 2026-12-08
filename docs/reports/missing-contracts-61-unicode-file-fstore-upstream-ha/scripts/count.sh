#!/bin/sh
# count.sh -- static call sites (calls/files) of the eight row-61 candidates
# across src/ and plugins/ (*.c) of the prepared 1a9b0d532 checkout,
# definitions, prototypes and comment lines excluded, each site listed; then
# any macro or static inline, the definitions and the include/ prototypes.
S=${S:-/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source}
NAMES="flb_convert_to_local_internal flb_convert_to_utf_internal flb_fstore_create flb_file_read flb_fstore_file_inactive flb_upstream_ha_node_get flb_hash_table_create_with_ttl flb_hash_table_set_case_sensitivity"
ALT="flb_convert_to_local_internal|flb_convert_to_utf_internal|flb_fstore_create|flb_file_read|flb_fstore_file_inactive|flb_upstream_ha_node_get|flb_hash_table_create_with_ttl|flb_hash_table_set_case_sensitivity"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int|flb_sds_t|struct [a-z_]+ \\*?) *\\*?$f" | grep -vE ":[0-9]+:$f\\(" | grep -vE ":[0-9]+:\s*(\*|\/\/)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "macros / static inlines:"
grep -rnE "define ($ALT)\\b|static inline.*\\b($ALT)\\b" $S/include $S/src | sed "s|$S/||"
echo "definitions:"
grep -rnE "^([a-zA-Z].*\\b)?($ALT)\\s*\\(" $S/src | grep -v ";" | sed "s|$S/||"
echo "prototypes in include/:"
grep -rnE "\\b($ALT)\\s*\\(" $S/include | sed "s|$S/||"
rm -f "$T"
