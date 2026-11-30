#!/bin/sh
# repin.sh BINARY LOG_DIR -- card C-IDENTITY-SITES-AFTER-UNBALANCED-BODY:
# with the fixed scanner, record at 046accf6 (this host's prepared tree, read
# only) the identities whose sites the fix changed (pin --check named them:
# XXH64_finalize in qcore-provider-librdkafka; onig_match, onig_region_free
# and onig_search in the user crate quirin-provider-onigmo, with its version
# probe reading the four prepared commands of src/flb_regex.c and
# src/flb_router.c, each passing -I .../lib/onigmo, as ONIGMO-PROVIDER-PLUGIN
# did: ONIGMO_DB, extracted to private/onigmo-selected-db.json)
# and the newly declared flb_config_prop_get (quirin-provider-fluent-bit).
# 66910c10 has no checkout on this host, so no identity is recorded there.
# Run through private/toolchain/env.sh (the version probe needs Clang).
BIN=$1
LOGS=$2
ROOT=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source
DB=${ONIGMO_DB:?set ONIGMO_DB to the selected database}
REPO=$(cd "$(dirname "$0")/../../../.." && pwd)
mkdir -p "$LOGS"
cd "$REPO" || exit 2
step() {
  name=$1; shift
  "$@" > "$LOGS/$name.log" 2>&1
  echo $? > "$LOGS/$name.exit"
  echo "$name $(cat "$LOGS/$name.exit")"
}
step pin-librdkafka "$BIN" pin --source-root "$ROOT" --crate qcore-provider-librdkafka \
  --function XXH64_finalize
step pin-fluent-bit "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit \
  --function flb_config_prop_get
QCORE_LIBRARY_VERSION_COMPILE_DATABASE=$DB
export QCORE_LIBRARY_VERSION_COMPILE_DATABASE
step pin-onigmo "$BIN" pin --load-path providers/user-crates-load-path.json \
  --source-root "$ROOT" --crate quirin-provider-onigmo \
  --function onig_match --function onig_region_free --function onig_search
