#!/bin/sh
# condvar.sh SIDE_TREE OUT -- the condvar/join census (rule 10q) over the
# 046accf6 prepared clone, as W47-FLB-LIB-STRICT-PAIRING's census.sh runs it
# (the same paths), twice: plain (plain.json) and under the declared lifecycle
# obligations of fluent_bit/lib_engine_thread.qv (lifecycle.json). A tree whose
# example takes `--thread-sync-module` (card RUST-SIDE-CONTRACT-MIGRATION) is
# given the tree's own libc/pthread_sync.qv. Read-only on the clone.
TREE=$(cd "$1" && pwd)
OUT=$2
ROOT=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source
BIN=$TREE/target/release/examples/condvar_join_census
LIFE=$TREE/providers/quirin-provider-fluent-bit/contracts/fluent_bit/lib_engine_thread.qv
SYNC=$TREE/providers/quirin-provider-libc/contracts/libc/pthread_sync.qv
mkdir -p "$OUT"
set --
if grep -q -- '--thread-sync-module=' "$TREE/crates/quirin-source-analysis/examples/condvar_join_census.rs"; then
  set -- "--thread-sync-module=$SYNC"
fi
"$BIN" "$@" "$ROOT" - src plugins lib/monkey include tests/runtime/in_tail.c '!src/fluent-bit.c' > "$OUT/plain.json" 2> "$OUT/plain.stderr"
echo $? > "$OUT/plain.exit"
"$BIN" "$@" "--lifecycle-module=$LIFE" "$ROOT" - src plugins lib/monkey include tests/runtime/in_tail.c '!src/fluent-bit.c' > "$OUT/lifecycle.json" 2> "$OUT/lifecycle.stderr"
echo $? > "$OUT/lifecycle.exit"
sha256sum "$ROOT/tests/runtime/in_tail.c" "$LIFE" "$SYNC" "$BIN" > "$OUT/inputs.sha256"
