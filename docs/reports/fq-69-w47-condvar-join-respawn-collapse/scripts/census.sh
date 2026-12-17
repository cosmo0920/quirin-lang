#!/bin/sh
# census.sh BIN OUT -- the rule 10q census, plain and under lib_engine_thread.qv, over
# the 90978ac6 export (fixed test), 90978ac6~1 (previous test), the da48bebb pin
# and the 046accf6 prepared clone; the W47 census paths.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-69
BIN=$1; OUT=$2
LIFE=$W/providers/quirin-provider-fluent-bit/contracts/fluent_bit/lib_engine_thread.qv
SYNC=$W/providers/quirin-provider-libc/contracts/libc/pthread_sync.qv
mkdir -p "$OUT"
for t in fixed:$W/private/m/fb-90978ac6 previous:$W/private/m/fb-90978ac6_1 pin:$W/private/m/fb-da48bebbd8 system:/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source; do
  n=${t%%:*}; root=${t#*:}
  "$BIN" "--thread-sync-module=$SYNC" "$root" - src plugins lib/monkey include tests/runtime/in_tail.c '!src/fluent-bit.c' > "$OUT/$n.plain.json" 2> "$OUT/$n.plain.stderr"; echo $? > "$OUT/$n.plain.exit"
  "$BIN" "--thread-sync-module=$SYNC" "--lifecycle-module=$LIFE" "$root" - src plugins lib/monkey include tests/runtime/in_tail.c '!src/fluent-bit.c' > "$OUT/$n.lifecycle.json" 2> "$OUT/$n.lifecycle.stderr"; echo $? > "$OUT/$n.lifecycle.exit"
done
echo done > "$OUT/all.done"
