#!/bin/sh
# pin.sh BINARY LOG_DIR [check] -- CFL-SDS-PRINTF-SLOT-MOVE-FORMS: record the
# reviewed declarations with `quirin-audit pin` at 046accf6 (this host's
# prepared tree, read only): cfl_sds_printf in quirin-provider-cfl's
# contracts.lock, flb_sds_printf, flb_sds_cat_utf8 and flb_sds_snprintf in
# quirin-provider-fluent-bit's; then check both crates' locks there and verify
# the contracts. FLB-SDS-REALLOC-CONTRACTS' pin.sh with this card's lists.
BIN=$1
LOGS=$2
MODE=${3:-pin}
ROOT=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source
REPO=$(cd "$(dirname "$0")/../../../.." && pwd)
mkdir -p "$LOGS"
cd "$REPO" || exit 2
step() {
  name=$1; shift
  "$@" > "$LOGS/$name.log" 2>&1
  echo $? > "$LOGS/$name.exit"
  echo "$name $(cat "$LOGS/$name.exit")"
}
if [ "$MODE" = pin ]; then
  step pin-cfl-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-cfl \
    --function cfl_sds_printf
  step pin-fluent-bit-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit \
    --function flb_sds_printf --function flb_sds_cat_utf8 --function flb_sds_snprintf
fi
step check-cfl-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-cfl --check
step check-fluent-bit-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit --check
step verify "$BIN" pin --verify-contracts
