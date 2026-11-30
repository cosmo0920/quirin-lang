#!/bin/sh
# pin.sh BINARY LOG_DIR [check] -- W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH:
# record the four reviewed qcore-provider-chunkio declarations that now state
# the ChunkIO log callback (cio_chunk_up_force, cio_chunk_down, _cio_file_up
# re-pinned; cio_chunk_lock new, all in chunkio/chunk_residency.qv) in the
# crate's contracts.lock with `quirin-audit pin` at 046accf6 (this host's
# prepared tree, read only), then check the lock at 046accf6 and 66910c10 and
# verify the contracts. W45-FB-BACKLOG-CIO-RETURN-CODES' pin.sh with the
# function list changed. Each step's output and exit go to their own files.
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
    --function cio_chunk_up_force --function cio_chunk_down --function _cio_file_up \
    --function cio_chunk_lock
fi
step check-chunkio-046accf6 "$BIN" pin --source-root "$ROOT" --crate qcore-provider-chunkio --check
step check-chunkio-66910c10 "$BIN" pin --source-root "$ROOT" --crate qcore-provider-chunkio \
  --check --revision 66910c10a4d7eafa810b84229cf2dcf7b0f26f97
step verify "$BIN" pin --verify-contracts
