#!/bin/sh
# census-internal.sh BIN OUT -- the plain rule 10q census (the production pre-pass reads it
# plain) over src, plugins, lib, include and tests/internal (whose TEST_LIST roots the
# production compile database contains), at the da48bebb pin and the 046accf6 clone.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-69
BIN=$1; OUT=$2
SYNC=$W/providers/quirin-provider-libc/contracts/libc/pthread_sync.qv
mkdir -p "$OUT"
for t in pin:$W/private/m/fb-da48bebbd8 system:/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source; do
  n=${t%%:*}; root=${t#*:}
  "$BIN" "--thread-sync-module=$SYNC" "$root" - src plugins lib include tests/internal '!src/fluent-bit.c' > "$OUT/$n.internal.json" 2> "$OUT/$n.internal.stderr"; echo $? > "$OUT/$n.internal.exit"
done
