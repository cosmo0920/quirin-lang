#!/bin/sh
# usage: parity.sh <side: base|tip> <rev: 046accf6|1a9b0d532>
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a227a902c762b1181
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-$2
if [ "$1" = base ]; then TREE=$W/private/arena/base-src; else TREE=$W; fi
BIN=$TREE/target/release/quirin-audit
OUT=$W/private/arena/parity/run-$1-$2
rm -rf "$OUT"; mkdir -p "$OUT"
export SOURCE_DATE_EPOCH=1767225600
export QCORE_LIBRARY_VERSION_COMPILE_DATABASE="$P/fluent-bit-clang-production/compile_commands.json"
sha256sum "$BIN" > "$OUT/binary.sha256"
date -u +%FT%TZ > "$OUT/started"
cd "$TREE" || exit 2
sh "$ENV" python3 "$W/scripts/gate_slot.py" audit -- \
  "$BIN" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$TREE/contract/profiles/fluent-bit" \
  --compile-database "$W/private/arena/parity/db-$2/compile_commands.json" \
  --selection "$W/docs/reports/r130-cfl-arena-custody/run/selection-$2.json" \
  --report "$OUT/resource-diagnostics.json" \
  --jobs 3 > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
date -u +%FT%TZ > "$OUT/finished"
cat "$OUT/exit"
