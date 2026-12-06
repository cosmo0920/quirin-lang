#!/bin/sh
# unit_refs.sh -- for each r128 lifecycle-census unit and each r129
# fluent-bit-system unit, the call sites of each row-51 candidate
# (definitions and comment lines excluded), as line numbers.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="flb_sched_timer_cb_create flb_plugin_proxy_symbol flb_hs_register_endpoint flb_lock_init flb_sqldb_last_id flb_upstream_get_config_map flb_tls_get_config_map flb_sched_timer_cb_destroy"
scan() {
  for u in "$@"; do
    echo "== $u"
    for f in $NAMES; do
      l=$(grep -nP "\\b$f\\s*\\(" $S/$u | grep -vE "^[0-9]+:(void|int|int64_t|struct [a-z_]+ \\*?) *\\*?$f" | grep -vE "^[0-9]+:\\s*(\\*|//)" | cut -d: -f1 | tr '\n' ' ')
      [ -n "$l" ] && echo "  $f: $l"
    done
  done
}
echo "# census units (r128 FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT selection)"
scan src/flb_input_chunk.c src/flb_input.c src/flb_filter.c src/flb_output.c src/flb_task.c src/flb_engine_dispatch.c plugins/in_tail/tail.c lib/chunkio/src/cio_chunk.c
echo "# system units (r129 system_refs.sh set)"
scan plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c
