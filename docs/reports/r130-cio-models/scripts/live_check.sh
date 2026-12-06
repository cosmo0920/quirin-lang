#!/bin/sh
# Card R130-CIO-MODELS: read-only pin checks of qcore-provider-chunkio at the
# live routes' revisions (USER DECISION 2026-12-05).
# Usage: live_check.sh QUIRIN_AUDIT REPO_ROOT OUT_DIR
bin=$1
root=$2
out=$3
mkdir -p "$out"
for pair in \
  66910c10:private/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source \
  046accf6:private/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source \
  6d12f29c:private/live-inputs/private/w47-tail/attempt-1/prep/fluent-bit-clang-source; do
  rev=${pair%%:*}
  tree=${pair#*:}
  "$bin" pin --source-root "$root/$tree" --check --crate qcore-provider-chunkio > "$out/check-$rev.log" 2>&1
  echo "$rev exit $?"
done
