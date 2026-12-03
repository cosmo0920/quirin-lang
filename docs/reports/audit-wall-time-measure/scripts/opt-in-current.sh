#!/bin/sh
# Card AUDIT-WALL-TIME-MEASURE: the opt-in current run (FB-LEDGER-LOG-ARGUMENT-
# ORDER's opt-in-current.sh: --monkey-linked, the side tree's generated user
# load path and OPENSSL-PROVIDER-PLUGIN's opt_in_providers.py selection), over
# a prepared Fluent Bit 1a9b0d53, at a given job count, timed: timed.py
# timestamps every stderr line and records wall, CPU and wait4 peak RSS;
# QCORE_AUDIT_PROGRESS=1 adds the route's per-phase and per-unit progress
# lines (stderr only; nothing else reads the variable). Extra arguments (for
# example --checkpoint-dir DIR [--resume]) are passed to `current`.
#
#   sh opt-in-current.sh SIDE_TREE OUT QUIRIN_AUDIT PREPARED JOBS [ARGS...]
TREE=$(cd "$1" && pwd)
OUT=$2
BIN=$3
P=$4
JOBS=$5
shift 5
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
S=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
cd "$TREE" || exit 2
sh "$ENV" python3 providers/package.py checkers > "$OUT/checkers.log" 2>&1
echo $? > "$OUT/checkers.exit"
python3 docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py "$TREE" > "$OUT/providers.args"
# NO_SYNC=1: measurement device only (drop_sync_modules.py); the 10p/10q
# sync pre-pass then does not run, and the run's verdicts are not the route's.
if [ "${NO_SYNC:-}" = 1 ]; then
  python3 "$S/drop_sync_modules.py" "$OUT/providers.args" || exit 2
fi
EXTRA=$(printf '%s\n' "$@")
set --
while IFS= read -r line; do set -- "$@" "$line"; done < "$OUT/providers.args"
if [ -n "$EXTRA" ]; then
  while IFS= read -r line; do set -- "$@" "$line"; done <<EOF
$EXTRA
EOF
fi
export SOURCE_DATE_EPOCH=1767225600
export QCORE_LIBRARY_VERSION_COMPILE_DATABASE="$P/fluent-bit-clang-production/compile_commands.json"
export QCORE_AUDIT_PROGRESS=1
sh "$ENV" python3 "$S/timed.py" "$OUT/run" -- \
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
  --jobs "$JOBS"
echo $? > "$OUT/exit"
