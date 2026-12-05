#!/bin/sh
# system_refs.sh -- for each fluent-bit-system unit, the call sites of each
# row-37 candidate (definitions excluded), as file:line.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="flb_config_exit flb_engine_evl_set flb_engine_flush flb_notification_cleanup flb_sched_timer_invalidate flb_engine_evl_get flb_router_match flb_env_destroy flb_callback_destroy flb_sched_destroy"
for u in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  echo "== $u"
  for f in $NAMES; do
    l=$(grep -nP "\\b$f\\s*\\(" $S/$u | grep -vE "^[0-9]+:(void|int|struct [a-z_]+ \\*?|FLB_INLINE [a-z ]+\\*?) *\\*?$f" | grep -vE "^[0-9]+:\\s*(\\*|//)" | cut -d: -f1 | tr '\n' ' ')
    [ -n "$l" ] && echo "  $f: $l"
  done
done
