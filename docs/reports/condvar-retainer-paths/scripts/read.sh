#!/bin/sh
# read.sh DIR DB: the census reading and the audit's own pre-pass of one
# prepared Fluent Bit database (DB is 1a9b0d532 or 046accf6), by the two
# example binaries in DIR, in an audit slot. Run from the worktree root.
D=$1; DB=$2
P=/home/cosmo/Documents/GitHub/quirin-lang/private
J=$P/fb-$DB/fluent-bit-clang-production/compile_commands.json
S=providers/quirin-provider-libc/contracts/libc/pthread_sync.qv
L=$(grep -rl resource_loop_owner providers --include='*.qv' | sort)
slot() { sh "$P/toolchain/env.sh" python3 scripts/gate_slot.py audit --deadline 10m -- "$@"; }
slot "$D/condvar_path_budgets" --thread-sync-module=$S "$J" > "$D/$DB.census.json" 2> "$D/$DB.census.err"; echo "census $?"
# shellcheck disable=SC2086
slot "$D/sync_prepass_run" "$J" $S $L > "$D/$DB.prepass.json" 2> "$D/$DB.prepass.err"; echo "prepass $?"
