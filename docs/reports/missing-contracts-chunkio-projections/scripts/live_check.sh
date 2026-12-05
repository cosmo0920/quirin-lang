#!/bin/sh
# Read-only pin --check of qcore-provider-chunkio at the three live revisions.
W=$(cd "$(dirname "$0")/../../../.." && pwd)
L=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
E=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
cd "$W" || exit 2
for pair in 66910c10:build/cycle19/c-gateway-wave-pin 046accf6:private/w45-fb/w46-external-callee-contracts/attempt-1 6d12f29c:private/w47-tail/attempt-1/prep; do
  r=${pair%%:*}; d=${pair#*:}
  sh "$E" target/debug/quirin-audit pin --source-root "$L/$d/fluent-bit-clang-source" --check --crate qcore-provider-chunkio > "private/mccio/check-$r.log" 2>&1
  echo "$r exit=$?"
done
