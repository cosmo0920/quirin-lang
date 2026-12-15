#!/bin/sh
# UNINIT-ARG-CENSUS: the two function-linker routes measured, run back to back
# inside ONE audit slot (scripts/gate_slot.py audit -- sh run-routes.sh ...).
# Arguments are exactly those `quirin-audit prepare --run [--fb-core]` chains.
#   sh run-routes.sh REPO PREPARED BIN OUT
REPO=$1; P=$2; BIN=$3; OUT=$4
mkdir -p "$OUT"
common() {
  "$BIN" current \
    --checkout "$P/fluent-bit-clang-source" \
    --profile-directory "$REPO/contract/profiles/fluent-bit" \
    --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
    --monkey-database "$P/monkey/monkey-build/compile_commands.json" \
    --monkey-linked \
    --jobs 12 \
    --function-linker "$P/function-fragments" "$@"
}
for route in core-throttle current; do
  mkdir -p "$OUT/$route"
  date -u +%FT%TZ > "$OUT/$route/started"
  if [ "$route" = core-throttle ]; then
    common --monkey-source-report "$OUT/$route/monkey-source.json" \
      --report "$OUT/$route/resource-diagnostics.json" \
      --selection "$REPO/contract/profiles/fluent-bit/core-throttle-selection.json" \
      --library-providers "$REPO/contract/profiles/fluent-bit/core-library-providers.json" \
      > "$OUT/$route/console.log" 2> "$OUT/$route/stderr.log"
  else
    common --monkey-source-report "$OUT/$route/monkey-source.json" \
      --report "$OUT/$route/resource-diagnostics.json" \
      > "$OUT/$route/console.log" 2> "$OUT/$route/stderr.log"
  fi
  echo $? > "$OUT/$route/exit"
  date -u +%FT%TZ > "$OUT/$route/finished"
done
