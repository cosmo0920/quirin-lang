#!/bin/sh
# Card R130-CIO-MODELS: call sites and definitions of the two corrected
# functions over src/, plugins/ and lib/chunkio/src/ of each prepared tree.
# Usage: count.sh TREE...   (each TREE is a fluent-bit-clang-source directory)
for tree in "$@"; do
  echo "== $tree"
  (cd "$tree" && grep -rn --include=*.c -E '\bcio_chunk_(is_locked|delete)[[:space:]]*\(' src plugins lib/chunkio/src)
  (cd "$tree" && grep -n -E 'cio_chunk_(is_locked|delete)' lib/chunkio/include/chunkio/cio_chunk.h)
done
