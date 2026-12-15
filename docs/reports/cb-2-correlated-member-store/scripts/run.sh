#!/bin/sh
# run.sh BINARY OUT -- narrow CB-2 reproduction over the 1a9b0d532 preparation
# (processor files byte-identical to 26af7778b95).
BIN=$1; OUT=$2
TREE=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/cb-2
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
mkdir -p "$OUT"
export QCORE_PROFILES="$TREE/contract/profiles"
export QCORE_CLANG=/usr/lib/llvm-21/bin/clang
export SOURCE_DATE_EPOCH=1767225600
"$BIN" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$TREE/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --selection "$TREE/private/cb2/selection.json" \
  --jobs 3 --report "$OUT/resource-diagnostics.json" > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
