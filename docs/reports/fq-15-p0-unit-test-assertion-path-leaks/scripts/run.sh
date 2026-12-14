#!/bin/sh
# FQ-15: unit-scoped `current --selection` over prepared Fluent Bit 046accf6,
# with the opt-in provider selection of the side tree.
#   sh run.sh SIDE_TREE OUT BIN
TREE=$(cd "$1" && pwd)
OUT=$2
BIN=$3
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
cd "$TREE" || exit 2
sh "$ENV" python3 "$TREE/scripts/gate_slot.py" build -- python3 providers/package.py checkers > "$OUT/checkers.log" 2>&1
echo $? > "$OUT/checkers.exit"
python3 docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py "$TREE" > "$OUT/providers.args"
set --
while IFS= read -r line; do set -- "$@" "$line"; done < "$OUT/providers.args"
export SOURCE_DATE_EPOCH=1767225600
export QCORE_LIBRARY_VERSION_COMPILE_DATABASE="$P/fluent-bit-clang-production/compile_commands.json"
sha256sum "$BIN" > "$OUT/binary.sha256"
date -u +%FT%TZ > "$OUT/start"
sh "$ENV" python3 "$TREE/scripts/gate_slot.py" audit --memory-budget 7G -- "$BIN" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$TREE/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --selection "$TREE/private/fq15/selection.json" \
  --load-path "$TREE/providers/user-crates-load-path.json" \
  "$@" \
  --report "$OUT/resource-diagnostics.json" \
  --jobs 2 > "$OUT/run.log" 2>&1
echo $? > "$OUT/exit"
date -u +%FT%TZ > "$OUT/end"
