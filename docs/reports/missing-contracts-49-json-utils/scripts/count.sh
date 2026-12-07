#!/bin/sh
# count.sh -- static call sites (calls/files) of the eight row-49 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then any macro or static inline, the
# definitions, and any existing declaration under providers/*/contracts.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
R=$(cd "$(dirname "$0")/../../../.." && pwd)
NAMES="flb_pack_json flb_utils_set_plugin_string_property flb_utils_url_split flb_pack_json_state flb_utils_error flb_utils_read_file flb_pack_json_recs flb_msgpack_expand_map"
ALT="flb_pack_json|flb_utils_set_plugin_string_property|flb_utils_url_split|flb_pack_json_state|flb_utils_error|flb_utils_read_file|flb_pack_json_recs|flb_msgpack_expand_map"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int) " > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
echo "macros / static inlines:"
grep -rnE "define ($ALT)\\b|static inline.*\\b($ALT)\\s*\\(" $S/include $S/src | sed "s|$S/||"
echo "definitions:"
grep -rnE "^[a-z].*\\b($ALT)\\s*\\(" $S/src | sed "s|$S/||"
echo "existing declarations (providers/*/contracts):"
grep -rnE "fn ($ALT)\\s*\\(" "$R"/providers/*/contracts | sed "s|$R/||"
rm -f "$T"
