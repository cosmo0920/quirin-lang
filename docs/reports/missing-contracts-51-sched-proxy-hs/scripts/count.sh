#!/bin/sh
# count.sh -- static call sites (calls/files) of the eight row-51 candidates
# across src/ and plugins/ (*.c) of the prepared 1a9b0d532 checkout,
# definitions, prototypes and comment lines excluded, each site listed; then
# any macro or static inline, the definitions and the include/ prototypes.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="flb_sched_timer_cb_create flb_plugin_proxy_symbol flb_hs_register_endpoint flb_lock_init flb_sqldb_last_id flb_upstream_get_config_map flb_tls_get_config_map flb_sched_timer_cb_destroy"
ALT="flb_sched_timer_cb_create|flb_plugin_proxy_symbol|flb_hs_register_endpoint|flb_lock_init|flb_sqldb_last_id|flb_upstream_get_config_map|flb_tls_get_config_map|flb_sched_timer_cb_destroy"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int|int64_t|struct [a-z_]+ \\*?) *\\*?$f" | grep -vE ":[0-9]+:\s*(\*|\/\/)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "macros / static inlines:"
grep -rnE "define ($ALT)\\b|static inline.*\\b($ALT)\\b" $S/include $S/src | sed "s|$S/||"
echo "definitions:"
grep -rnE "^[a-zA-Z].*\\b($ALT)\\s*\\(" $S/src | grep -v ";" | sed "s|$S/||"
echo "prototypes in include/:"
grep -rnE "\\b($ALT)\\s*\\(" $S/include | sed "s|$S/||"
rm -f "$T"
