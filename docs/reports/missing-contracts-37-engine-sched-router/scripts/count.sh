#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-37 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then any macro or static inline, and
# the definitions.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="flb_config_exit flb_engine_evl_set flb_engine_flush flb_notification_cleanup flb_sched_timer_invalidate flb_engine_evl_get flb_router_match flb_env_destroy flb_callback_destroy flb_sched_destroy"
ALT="flb_config_exit|flb_engine_evl_set|flb_engine_flush|flb_notification_cleanup|flb_sched_timer_invalidate|flb_engine_evl_get|flb_router_match|flb_env_destroy|flb_callback_destroy|flb_sched_destroy"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int|struct [a-z_]+ \\*?|FLB_INLINE [a-z ]+\\*?) *\\*?$f" | grep -vE ":[0-9]+:\s*(\*|\/\/)" > $T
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
