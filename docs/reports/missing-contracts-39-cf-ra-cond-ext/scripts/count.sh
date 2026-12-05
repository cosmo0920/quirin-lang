#!/bin/sh
# count.sh -- static call sites (calls/files) of the eight row-39 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then any macro or static inline and
# the definitions.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="flb_upstream_queue_get flb_ra_parser_destroy flb_cf_create_from_file flb_cf_key_translate flb_cfl_ra_destroy flb_condition_evaluate flb_cf_create flb_cf_group_create"
ALT="flb_upstream_queue_get|flb_ra_parser_destroy|flb_cf_create_from_file|flb_cf_key_translate|flb_cfl_ra_destroy|flb_condition_evaluate|flb_cf_create|flb_cf_group_create"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int|flb_sds_t|struct flb_cf|struct flb_cf_group|struct flb_upstream_queue) " > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
echo "macros / static inlines:"
grep -rnE "define ($ALT)\\b|static inline.*\\b($ALT)\\b" $S/include $S/src | sed "s|$S/||"
echo "definitions:"
grep -rnE "^[a-z].*\\b($ALT)\\s*\\(" $S/src | sed "s|$S/||"
rm -f "$T"
