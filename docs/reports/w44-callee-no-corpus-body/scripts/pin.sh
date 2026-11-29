#!/bin/sh
# pin.sh BINARY LOG_DIR [check] -- W44-CALLEE-NO-CORPUS-BODY: record the
# reviewed declarations with `quirin-audit pin` at 046accf6 (this host's
# prepared tree, read only): the libc ones are `revision flexible`, so the
# lock records their contract digests only; the Fluent Bit ones are pinned
# to their reviewed definitions. Then check both crates' locks there and
# verify the contracts. 66910c10 has no checkout on this host, so no
# identity is recorded there; the card fetched each declared function's
# file at 66910c10 from the public upstream repository and found every
# definition byte-identical (scripts/bodies.py, the report).
# FLB-SDS-REALLOC-CONTRACTS' pin.sh with this card's lists.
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
  for f in strncasecmp strspn atof rand cnd_signal cnd_broadcast pread isatty chdir \
           setegid seteuid strptime fgets feof; do
    set -- "$@" --function "$f"
  done
  step pin-libc-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-libc "$@"
  set --
  for f in flb_kv_init flb_utils_bool flb_utils_size_to_bytes \
           flb_utils_time_to_seconds flb_utils_bytes_to_human_readable_size \
           flb_log_get_level_str flb_mp_count flb_random_bytes flb_time_get; do
    set -- "$@" --function "$f"
  done
  step pin-fluent-bit-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit "$@"
fi
step check-libc-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-libc --check
step check-fluent-bit-046accf6 "$BIN" pin --source-root "$ROOT" --crate quirin-provider-fluent-bit --check
step verify "$BIN" pin --verify-contracts
