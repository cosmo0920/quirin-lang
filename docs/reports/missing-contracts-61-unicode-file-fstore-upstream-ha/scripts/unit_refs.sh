#!/bin/sh
# unit_refs.sh -- for each r128 lifecycle-census unit and each r129
# fluent-bit-system unit, the call sites of each row-61 candidate
# (definitions and comment lines excluded), as line numbers.
S=${S:-/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source}
NAMES="flb_convert_to_local_internal flb_convert_to_utf_internal flb_fstore_create flb_file_read flb_fstore_file_inactive flb_upstream_ha_node_get flb_hash_table_create_with_ttl flb_hash_table_set_case_sensitivity"
scan() {
  for u in "$@"; do
    echo "== $u"
    for f in $NAMES; do
      l=$(grep -nP "\\b$f\\s*\\(" $S/$u | grep -vE "^[0-9]+:(void|int|flb_sds_t|struct [a-z_]+ \\*?) *\\*?$f" | grep -vE "^[0-9]+:\\s*(\\*|//)" | cut -d: -f1 | tr '\n' ' ')
      [ -n "$l" ] && echo "  $f: $l"
    done
  done
}
echo "# census units (r128 FB-PLUGIN-CHUNK-LIFECYCLE-AUDIT selection)"
scan src/flb_input_chunk.c src/flb_input.c src/flb_filter.c src/flb_output.c src/flb_task.c src/flb_engine_dispatch.c plugins/in_tail/tail.c lib/chunkio/src/cio_chunk.c
echo "# system units (r129 system_refs.sh set)"
scan plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c
echo "# slice unit (live slice route)"
scan plugins/in_tail/tail_config.c
