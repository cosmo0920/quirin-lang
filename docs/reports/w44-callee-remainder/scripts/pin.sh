#!/bin/sh
# pin.sh BINARY LOG_DIR [pin|check] -- W44-CALLEE-REMAINDER: record the
# reviewed declarations with `quirin-audit pin` at 046accf6 (this host's
# prepared tree, read only): the libc ones are `revision flexible`, so the
# lock records their contract digests only; the Fluent Bit and CMetrics ones
# are pinned to their reviewed definitions. `check` (also run after `pin`)
# checks the three crates' locks there and verifies the contracts. 66910c10
# has no checkout on this host, so no identity is recorded there; the card
# fetched each declared function's file at 66910c10 from the public upstream
# repository and found every definition byte-identical (scripts/bodies.py,
# the report). W44-CALLEE-NO-CORPUS-BODY's pin.sh with this card's lists.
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
  for f in labs getenv backtrace getentropy uname getpwnam; do
    set -- "$@" --function "$f"
  done
  step pin-libc-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-libc "$@"
  set --
  for f in flb_ring_buffer_mark_flushed flb_router_chunk_context_init \
           flb_net_ctx_init flb_net_setup_init flb_tls_set_verify_hostname \
           flb_pack_init flb_http_server_property_is_allowed flb_plugin_alias_get; do
    set -- "$@" --function "$f"
  done
  step pin-fluent-bit-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit "$@"
  set --
  for f in prometheus__label__init prometheus__time_series__init \
           prometheus__metric_metadata__init prometheus__sample__init \
           prometheus__write_request__init prometheus__write_request__get_packed_size \
           prometheus__write_request__pack prometheus__write_request__unpack \
           prometheus__write_request__free_unpacked; do
    set -- "$@" --function "$f"
  done
  step pin-cmetrics-046accf6 "$BIN" pin --source-root "$ROOT" --crate qcore-provider-cmetrics "$@"
fi
step check-libc-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-libc --check
step check-fluent-bit-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit --check
step check-cmetrics-046accf6 "$BIN" pin --source-root "$ROOT" --crate qcore-provider-cmetrics --check
step verify "$BIN" pin --verify-contracts
