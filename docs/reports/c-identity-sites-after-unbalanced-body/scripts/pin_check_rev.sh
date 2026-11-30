#!/bin/sh
# pin_check_rev.sh BIN OUTDIR REV -- card C-IDENTITY-SITES-AFTER-UNBALANCED-BODY:
# pin --check of every shipped crate (resource, bounds, outer) and of the user
# crates at revision REV of the prepared Fluent Bit checkout's object store
# (read only; `--revision` reads that commit's blobs, never the working tree).
W=${TREE:-/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af110b63606218656}
R=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source
B=$1; O=$2; REV=$3
cd "$W" || exit 2
mkdir -p "$O"
run() { n=$1; shift; "$B" "$@" > "$O/$n.log" 2>&1; echo "$n $?" | tee -a "$O/exits"; }
: > "$O/exits"
run check pin --source-root "$R" --check --revision "$REV"
run check-bounds pin --source-root "$R" --check --bounds --revision "$REV"
run check-outer pin --source-root "$R" --check --outer --revision "$REV"
run check-user pin --source-root "$R" --check --revision "$REV" --load-path providers/user-crates-load-path.json
