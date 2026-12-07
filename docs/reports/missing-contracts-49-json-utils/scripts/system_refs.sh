#!/bin/sh
# system_refs.sh -- calls of any row-49 candidate in each of the
# r128 lifecycle-census units and the eight fluent-bit-system units (union).
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
RE='flb_pack_json|flb_utils_set_plugin_string_property|flb_utils_url_split|flb_pack_json_state|flb_utils_error|flb_utils_read_file|flb_pack_json_recs|flb_msgpack_expand_map'
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c src/flb_input.c src/flb_filter.c plugins/in_tail/tail.c lib/chunkio/src/cio_chunk.c; do
  printf '%s %s\n' "$f" "$(grep -cE "\\b($RE)\\s*\\(" $S/$f)"
done
