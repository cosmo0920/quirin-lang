#!/bin/sh
# opt-in-current.sh SIDE_TREE OUT QUIRIN_AUDIT PREPARED
# fb-retry-or6-element-identity/scripts/opt-in-current.sh with the archived
# opt_in_providers.py path and a gate_slot audit slot.
TREE=$(cd "$1" && pwd)
OUT=$2
BIN=$3
P=$4
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
cd "$TREE" || exit 2
sh "$ENV" python3 providers/package.py checkers > "$OUT/checkers.log" 2>&1
echo $? > "$OUT/checkers.exit"
python3 docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py "$TREE" > "$OUT/providers.args"
set --
while IFS= read -r line; do set -- "$@" "$line"; done < "$OUT/providers.args"
export SOURCE_DATE_EPOCH=1767225600
export QCORE_LIBRARY_VERSION_COMPILE_DATABASE="$P/fluent-bit-clang-production/compile_commands.json"
date -u +%FT%TZ > "$OUT/started"
sh "$ENV" python3 "$TREE/scripts/gate_slot.py" audit -- sh "$ENV" \
  "$BIN" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$TREE/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --monkey-database "$P/monkey/monkey-build/compile_commands.json" \
  --monkey-source-report "$OUT/monkey-source.json" \
  --monkey-linked \
  --load-path "$TREE/providers/user-crates-load-path.json" \
  "$@" \
  --report "$OUT/resource-diagnostics.json" \
  --jobs 12 > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
date -u +%FT%TZ > "$OUT/finished"
