#!/bin/sh
# check.sh BIN OUTDIR : pin --check for every crate/lock kind at 046accf6
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af110b63606218656
R=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source
B=$1; O=$2
cd "$W" || exit 2
mkdir -p "$O"
run() { n=$1; shift; "$B" "$@" > "$O/$n.log" 2>&1; echo "$n $?" | tee -a "$O/exits"; }
: > "$O/exits"
run check pin --source-root "$R" --check
run check-bounds pin --source-root "$R" --check --bounds
run check-outer pin --source-root "$R" --check --outer
run check-user pin --source-root "$R" --check --load-path providers/user-crates-load-path.json
run check-libevent pin --source-root "$W/third_party/libevent" --check --crate qcore-provider-libevent
run verify pin --verify-contracts
run verify-user pin --verify-contracts --load-path providers/user-crates-load-path.json
