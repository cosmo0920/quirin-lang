#!/bin/sh
# one_unit.sh SIDE_TREE OUT -- CFL-SDS-PRINTF-SLOT-MOVE-FORMS quick probe:
# opt-in-current.sh's command over one selected unit
# (ctr-text-selection.json: lib/ctraces/src/ctr_encode_text.c, the one
# analysed unit calling the card's callees on the opt-in route), no Monkey
# linking, the side tree's own release quirin-audit.
TREE=$(cd "$1" && pwd)
OUT=$2
SEL=$(cd "$(dirname "$0")" && pwd)/ctr-text-selection.json
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
mkdir -p "$OUT"
OUT=$(cd "$OUT" && pwd)
cd "$TREE" || exit 2
python3 docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py "$TREE" > "$OUT/providers.args"
set --
while IFS= read -r line; do set -- "$@" "$line"; done < "$OUT/providers.args"
export SOURCE_DATE_EPOCH=1767225600
sh "$ENV" "$TREE/target/release/quirin-audit" current \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$TREE/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --selection "$SEL" \
  --load-path "$TREE/providers/user-crates-load-path.json" \
  "$@" \
  --report "$OUT/resource-diagnostics.json" \
  --jobs 4 > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
