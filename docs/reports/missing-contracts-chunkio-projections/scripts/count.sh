#!/bin/sh
# count.sh -- static call sites (calls/files) of the eight ChunkIO projection
# candidates across src/, plugins/ and lib/chunkio/src/ of the prepared
# 1a9b0d532 checkout, definitions and prototypes excluded, each site listed;
# then every definition, macro or static inline of the candidates; then the
# calls in the eight fluent-bit-system units and the three vendored pinned
# corpus ChunkIO units; then every existing declaration under providers/.
R=/home/cosmo/Documents/GitHub/quirin-lang
S=$R/private/fb-1a9b0d532/fluent-bit-clang-source
W=$(cd "$(dirname "$0")/../../../.." && pwd)
P=$W/compiler/tests/fixtures/pinned/fluent-bit/source
T=$(mktemp)
C="cio_chunk_delete cio_stream_delete cio_memfs_close cio_chunk_is_locked cio_chunk_counter_total_add cio_chunk_counter_total_sub cio_chunk_counter_total_up_add cio_chunk_counter_total_up_sub"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins $S/lib/chunkio/src \
    | grep -vE ":[0-9]+:(void|int|size_t)[ (]" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
echo "== definitions, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" \
    $S/lib/chunkio/src $S/lib/chunkio/include $S/src $S/include | sed "s|$S/||"
done
A='\b(cio_chunk_delete|cio_stream_delete|cio_memfs_close|cio_chunk_is_locked|cio_chunk_counter_total_(up_)?(add|sub))\s*\('
echo "== fluent-bit-system units"
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$A" $S/$f)"
done
echo "== vendored pinned corpus units (66910c10 bytes)"
for f in lib/chunkio/src/cio_chunk.c lib/chunkio/src/cio_error.c lib/chunkio/src/cio_memfs.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$A" $P/$f)"
  grep -nP "$A" $P/$f || true
done
echo "== existing declarations under providers/*/contracts"
for f in $C; do
  grep -rn "fn $f\\s*(" $W/providers/*/contracts | sed "s|$W/||"
done
rm -f "$T"
