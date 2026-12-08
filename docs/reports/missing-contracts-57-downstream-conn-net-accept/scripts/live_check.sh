#!/bin/sh
# live_check.sh -- read-only `quirin-audit pin --check` of
# quirin-provider-fluent-bit at the three live routes' revisions; logs go to
# the worktree's private/mc57/. Prints each exit, the lines naming this
# card's five functions, and each crate-wide summary line.
R=$(cd "$(dirname "$0")/../../../.." && pwd)
E=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
L=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
F='flb_net_accept|flb_downstream_pause|flb_downstream_resume|flb_downstream_conn_pending_destroy|flb_connection_unset_connection_timeout'
for r in 66910c10:build/cycle19/c-gateway-wave-pin \
         046accf6:private/w45-fb/w46-external-callee-contracts/attempt-1 \
         6d12f29c:private/w47-tail/attempt-1/prep; do
  n=${r%%:*}; d=$L/${r#*:}/fluent-bit-clang-source
  sh "$E" "$R/target/release/quirin-audit" pin --source-root "$d" --check \
    --crate quirin-provider-fluent-bit > "$R/private/mc57/check-$n.log" 2>&1
  echo "$n exit $?"
  grep -E "$F" "$R/private/mc57/check-$n.log"
  tail -2 "$R/private/mc57/check-$n.log"
done
