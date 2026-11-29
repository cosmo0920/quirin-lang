#!/bin/sh
# run.sh NAME TAR -- FB-MBL-APPEND-REGION-IMPORT (FB-MBL-PINNED-BODIES' run.sh, this worktree): extract TAR (a
# `git archive` of the measured revision) into side-NAME with the pinned
# libevent submodule, build its release quirin-audit, then run the
# fluent-bit-system route into run-NAME/system and the opt-in current
# --monkey-linked route into run-NAME/optin, with FB-RETRY-OR6-ELEMENT-IDENTITY's
# system.sh unchanged and this directory's opt-in-current.sh (its copy, the
# provider selector at its archive path).
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a148a7b65d8ecd350
R=$W/docs/reports/fb-retry-or6-element-identity/scripts
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$T" "$O"
tar -x -C "$T" -f "$2" || exit 2
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
sh "$R/system.sh" "$T" "$O/system"
sh "$W/docs/reports/fb-mbl-append-region-import/scripts/opt-in-current.sh" "$T" "$O/optin" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
