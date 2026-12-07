#!/bin/sh
# Card R131-CONST-REFINES-MUT: read-only `pin --check` of the chunkio crate at
# the three live-route revisions (brief: "Pin at the live routes' revisions").
# Usage: pin_check.sh BINARY OUTDIR
Q=/home/cosmo/Documents/GitHub/quirin-lang
W=$Q/.claude/worktrees/agent-af261254595c17eaa
bin=$1
out=$2
mkdir -p "$out"
cd "$W" || exit 2
for pair in \
  66910c10:$Q/private/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source \
  046accf6:$Q/private/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source \
  6d12f29c:$Q/private/live-inputs/private/w47-tail/attempt-1/prep/fluent-bit-clang-source
do
  rev=${pair%%:*}; tree=${pair#*:}
  "$bin" pin --source-root "$tree" --check --crate qcore-provider-chunkio > "$out/$rev.log" 2>&1
  echo $? > "$out/$rev.exit"
done
