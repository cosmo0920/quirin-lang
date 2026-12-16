#!/bin/sh
# Card OUT-PARAM-UNCONDITIONAL-WRITERS: the unit-level reproduction over the
# Fluent Bit 26af7778b preparation (`quirin-audit prepare --revision
# 26af7778b95dcdd148e4abe7afdddc94a7a2dcd7`, a real git checkout), on the
# function-linker route `prepare --run` takes, restricted to the selection.
# The side tree TREE is a `git archive` of the revision measured; its own
# `providers/package.py checkers` step has run first.
#
#   sh run.sh TREE QUIRIN_AUDIT PREPARED OUT
TREE=$(cd "$1" && pwd)
BIN=$2
P=$3
OUT=$4
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
SEL=$(cd "$(dirname "$0")/../run" && pwd)/selection.json
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
export SOURCE_DATE_EPOCH=1767225600
date -u +%FT%TZ > "$OUT/started"
sh "$ENV" python3 "$TREE/scripts/gate_slot.py" audit --receipt "$OUT/slot.json" -- \
  "$BIN" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$TREE/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --monkey-database "$P/monkey/monkey-build/compile_commands.json" \
  --monkey-linked \
  --monkey-source-report "$OUT/monkey-source.json" \
  --selection "$SEL" \
  --library-providers "$TREE/contract/profiles/fluent-bit/core-library-providers.json" \
  --function-linker "$OUT/function-fragments" \
  --memory-budget-mib 7168 \
  --report "$OUT/resource-diagnostics.json" \
  --jobs 3 > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
date -u +%FT%TZ > "$OUT/finished"
