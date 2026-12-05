#!/bin/sh
# count.sh -- static call sites (calls/files) of the seven row-36 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then any macro or static inline, the
# definitions, and the multiline sources the build compiles.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="flb_ml_parser_create flb_ml_group_cat flb_ml_destroy flb_ml_parser_init flb_ml_register_context flb_ml_stream_group_purge_metadata flb_ml_rule_destroy"
ALT="flb_ml_parser_create|flb_ml_group_cat|flb_ml_destroy|flb_ml_parser_init|flb_ml_register_context|flb_ml_stream_group_purge_metadata|flb_ml_rule_destroy"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int|struct flb_ml_parser|struct flb_ml_mode) " > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
echo "macros / static inlines:"
grep -rnE "define ($ALT)\\b|static inline.*\\b($ALT)\\b" $S/include $S/src | sed "s|$S/||"
echo "definitions:"
grep -rnE "^[a-z].*\\b($ALT)\\s*\\(" $S/src | sed "s|$S/||"
echo "built multiline sources (src/multiline/CMakeLists.txt):"
grep -o "multiline/[a-z_]*\\.c" $S/src/multiline/CMakeLists.txt
rm -f "$T"
