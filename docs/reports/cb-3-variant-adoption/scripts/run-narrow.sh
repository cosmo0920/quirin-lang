#!/bin/sh
# run-narrow.sh BIN OUT: narrow fluent-bit-plugin current over private/cb3-selection.json at 26af7778
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/cb-3
BIN=$1; OUT=$2
P=$W/private/fb-26af7778
mkdir -p "$OUT"
unset QCORE_SOURCE_CONTRACTS QCORE_RETURN_CENSUS QCORE_CHUNKIO_PACKAGE
export QCORE_CLANG=/usr/lib/llvm-21/bin/clang
export SOURCE_DATE_EPOCH=1767225600
cd $W
sha256sum "$BIN" > "$OUT/binary.sha256"
python3 $W/scripts/gate_slot.py audit -- "$BIN" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$W/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --selection "$W/private/cb3-selection.json" \
  --library-providers "$W/contract/profiles/fluent-bit/core-library-providers.json" \
  --jobs 4 --report "$OUT/resource-diagnostics.json" > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
cat "$OUT/exit"
