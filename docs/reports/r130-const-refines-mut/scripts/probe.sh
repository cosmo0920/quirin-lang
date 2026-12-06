#!/bin/sh
# Card R130-CONST-REFINES-MUT probe: cio_chunk_is_locked's definition,
# prototype and call sites at the four revisions, and every existing
# declaration of it in the provider corpus. Read only.
Q=/home/cosmo/Documents/GitHub/quirin-lang
W=$Q/.claude/worktrees/agent-a1a0851f2d70fe75a
for pair in \
  1a9b0d532:$Q/private/fb-1a9b0d532/fluent-bit-clang-source \
  66910c10:$Q/private/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source \
  046accf6:$Q/private/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source \
  6d12f29c:$Q/private/live-inputs/private/w47-tail/attempt-1/prep/fluent-bit-clang-source
do
  rev=${pair%%:*}; tree=${pair#*:}
  echo "== $rev"
  ( cd "$tree" && grep -n -A3 '^int cio_chunk_is_locked' lib/chunkio/src/cio_chunk.c )
  ( cd "$tree" && grep -n 'cio_chunk_is_locked' lib/chunkio/include/chunkio/cio_chunk.h )
  ( cd "$tree" && grep -rn --include=*.c 'cio_chunk_is_locked(' src plugins lib | grep -v '^lib/chunkio/src/cio_chunk.c:512:' )
done
echo "== provider corpus declarations"
( cd "$W" && grep -rn 'fn cio_chunk_is_locked' providers contract )
