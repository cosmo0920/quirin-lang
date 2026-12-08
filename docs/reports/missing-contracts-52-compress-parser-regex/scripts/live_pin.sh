#!/bin/sh
# live_pin.sh -- record flb_decompress and flb_decompression_context_create
# at the three live routes' revisions (bodies read there; custody
# unchanged), then rerun live_check.sh. Logs go to private/mc52/.
R=$(cd "$(dirname "$0")/../../../.." && pwd)
E=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
L=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
for r in 66910c10:build/cycle19/c-gateway-wave-pin \
         046accf6:private/w45-fb/w46-external-callee-contracts/attempt-1 \
         6d12f29c:private/w47-tail/attempt-1/prep; do
  n=${r%%:*}; d=$L/${r#*:}/fluent-bit-clang-source
  sh "$E" "$R/target/release/quirin-audit" pin --source-root "$d" \
    --crate quirin-provider-fluent-bit \
    --function flb_decompress --function flb_decompression_context_create \
    > "$R/private/mc52/pinfn-$n.log" 2>&1
  echo "$n pin exit $?"
  tail -4 "$R/private/mc52/pinfn-$n.log"
done
