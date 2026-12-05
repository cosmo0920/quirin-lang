#!/bin/sh
# count.sh -- static call sites (calls/files) of the eleven row-40 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then every definition, macro or
# static inline of the candidates under src/ and include/.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
C="flb_unescape_string flb_crypto_cleanup flb_utils_timer_consume flb_crypto_sign_simple flb_hmac_simple flb_hash_simple_batch flb_utils_split_free_entry flb_sds_list_destroy_str_array flb_utils_uuid_v4_gen flb_time_msleep flb_time_diff"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:(void|int|double|char \\*)[ (]" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
echo "== definitions, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" $S/src $S/include \
    | sed "s|$S/||"
done
rm -f "$T"
