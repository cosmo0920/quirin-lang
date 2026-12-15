#!/bin/sh
# run-narrow.sh BIN OUT: card CB-1, the fluent-bit-plugin route's current arguments over
# cb1-selection.json (six units) at Fluent Bit 26af7778, from the worktree-private
# preparation private/fb-26af7778 (a git archive committed as a local repository,
# tree 511f1de49a4c equal to 26af7778's; checkers installed by providers/package.py checkers).
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/cb-1
BIN=$1; OUT=$2
P=$W/private/fb-26af7778
mkdir -p "$OUT"
unset QCORE_SOURCE_CONTRACTS QCORE_RETURN_CENSUS QCORE_CHUNKIO_PACKAGE
export QCORE_CLANG=/usr/lib/llvm-21/bin/clang
export SOURCE_DATE_EPOCH=1767225600
cd $W
"$BIN" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$W/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --selection "$W/private/cb1-selection.json" \
  --library-providers "$W/contract/profiles/fluent-bit/core-library-providers.json" \
  --jobs 4 --report "$OUT/resource-diagnostics.json" > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
