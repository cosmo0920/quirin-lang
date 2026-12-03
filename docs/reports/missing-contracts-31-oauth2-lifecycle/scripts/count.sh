#!/bin/sh
# count.sh -- static call sites (calls/files) of the six row-31 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then any macro or static inline.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
for f in flb_oauth2_jwt_destroy flb_oauth2_token_get flb_oauth2_create flb_oauth2_payload_clear flb_oauth2_token_expired flb_oauth2_parse_json_response; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|char|int|struct flb_oauth2) " > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
grep -rnE "define flb_oauth2|static inline.*flb_oauth2" $S/include
rm -f "$T"
