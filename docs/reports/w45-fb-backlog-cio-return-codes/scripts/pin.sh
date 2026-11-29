#!/bin/sh
# pin.sh BINARY LOG_DIR [check] -- W45-FB-BACKLOG-CIO-RETURN-CODES: record the
# two reviewed qcore-provider-chunkio declarations (cio_error_get in
# chunkio/chunk_residency.qv, cio_chunk_get_real_size in chunkio/chunk_sizes.qv)
# in the crate's contracts.lock with `quirin-audit pin` at 046accf6 (this
# host's prepared tree, read only), then check the lock at 046accf6 and verify
# the contracts. lib/chunkio is byte-identical at 66910c10 (compared from a
# `git archive` of that revision); the lock set is tied to 046accf6, so no
# 66910c10 identity is written. Each step's output and exit go to their own files.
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
  step pin-046accf6 "$BIN" pin --source-root "$ROOT" --crate qcore-provider-chunkio \
    --function cio_error_get --function cio_chunk_get_real_size
fi
step check-chunkio-046accf6 "$BIN" pin --source-root "$ROOT" --crate qcore-provider-chunkio --check
step check-chunkio-66910c10 "$BIN" pin --source-root "$ROOT" --crate qcore-provider-chunkio \
  --check --revision 66910c10a4d7eafa810b84229cf2dcf7b0f26f97
step verify "$BIN" pin --verify-contracts
