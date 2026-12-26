#!/bin/sh
# run_units.sh SIDE_TREE BINARY OUT -- the opt-in current command over
# selection.json's units on the prepared Fluent Bit 1a9b0d532 (no Monkey
# linking). A narrow before/after device, never a baseline.
TREE=$(cd "$1" && pwd); BIN=$2; OUT=$3
S=$(cd "$(dirname "$0")" && pwd)
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
[ -e "$OUT" ] && { echo "$OUT exists" >&2; exit 2; }
mkdir -p "$OUT"; OUT=$(cd "$OUT" && pwd)
cd "$TREE" || exit 2
python3 docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py "$TREE" > "$OUT/providers.args" || exit 2
set --
while IFS= read -r line; do set -- "$@" "$line"; done < "$OUT/providers.args"
export SOURCE_DATE_EPOCH=1767225600
export QCORE_LIBRARY_VERSION_COMPILE_DATABASE="$P/fluent-bit-clang-production/compile_commands.json"
python3 scripts/gate_slot.py audit --receipt "$OUT/slot.json" -- sh "$ENV" "$BIN" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$TREE/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --selection "$S/selection.json" \
  --load-path "$TREE/providers/user-crates-load-path.json" \
  "$@" \
  --report "$OUT/resource-diagnostics.json" \
  --jobs 3 > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
