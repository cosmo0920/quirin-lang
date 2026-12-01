#!/bin/sh
# run.sh NAME REV -- extract a `git archive` of REV into private/m/side-NAME
# (with the pinned libevent submodule cloned in), build its release
# quirin-audit, then run the opt-in current route into private/m/run-NAME and
# the fluent-bit-system route into private/m/sys-NAME, each heavy step
# through scripts/gate_slot.py. C-IDENTITY-SITES-AFTER-UNBALANCED-BODY's
# run.sh with this card's worktree and gate slots.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a8df2cf1e9735923f
S=$W/docs/reports/derived-base-cast-reading/scripts
G="python3 $W/scripts/gate_slot.py"
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$T" "$O"
git -C "$W" archive "$2" | tar -x -C "$T" || exit 2
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
$G build --receipt "$O/build.receipt.json" -- sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
$G audit --receipt "$O/opt-in.receipt.json" -- sh "$S/opt-in-current.sh" "$T" "$O" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
$G audit --receipt "$O/system.receipt.json" -- sh "$S/system.sh" "$T" "$W/private/m/sys-$N"
