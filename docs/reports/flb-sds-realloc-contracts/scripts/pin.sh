#!/bin/sh
# pin.sh BINARY LOG_DIR [check] -- FLB-SDS-REALLOC-CONTRACTS: record the
# reviewed fluent_bit/sds_lifetime.qv declarations in quirin-provider-fluent-bit's
# contracts.lock with `quirin-audit pin` at 046accf6 (this host's prepared
# tree, read only), then check the crate's lock there and verify the
# contracts. 66910c10 has no checkout on this host, so no identity is
# recorded there; the card fetched src/flb_sds.c and include/fluent-bit/flb_sds.h
# at 66910c10 from the public upstream repository and found both
# byte-identical to 046accf6's (the report). Each step's output and exit go to
# their own files. FB-RETRY-LIFECYCLE-CONTRACTS' pin.sh with this card's list.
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
  set --
  for f in flb_sds_create flb_sds_create_size flb_sds_trim flb_sds_increase flb_sds_cat \
           flb_sds_copy flb_sds_cat_safe flb_sds_snprintf flb_sds_len flb_sds_is_empty \
           flb_sds_len_set flb_sds_alloc flb_sds_avail flb_sds_cmp flb_sds_casecmp; do
    set -- "$@" --function "$f"
  done
  step pin-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit "$@"
fi
step check-fluent-bit-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit --check
step verify "$BIN" pin --verify-contracts
