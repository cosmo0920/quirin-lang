#!/bin/sh
# read.sh OUT BIN [--root-steps=N --entry-steps=N --paths=N --entries=N --lifecycle-module=M]
# One reading of the prepared Fluent Bit database by the condvar_path_budgets
# example, in an audit slot, under a 32 GiB address-space cap and a wall limit
# (DL, default 10m). Run from the worktree root.
OUT=$1; BIN=$2; shift 2
P=/home/cosmo/Documents/GitHub/quirin-lang/private
exec sh "$P/toolchain/env.sh" python3 scripts/gate_slot.py audit --deadline "${DL:-10m}" -- \
  prlimit --as=34359738368 "$BIN" \
  --thread-sync-module=providers/quirin-provider-libc/contracts/libc/pthread_sync.qv "$@" \
  "$P/fb-1a9b0d532/fluent-bit-clang-production/compile_commands.json" > "$OUT.json" 2> "$OUT.err"
