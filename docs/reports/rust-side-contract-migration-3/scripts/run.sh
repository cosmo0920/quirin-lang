#!/bin/sh
# run.sh NAME TAR -- extract TAR (a `git archive` of the measured revision)
# into private/m/side-NAME (with the pinned libevent submodule cloned in),
# build its release quirin-audit in a `build` slot, then run the opt-in
# current route, the fluent-bit-system route (null projection on) and the
# fluent-bit-system route with rules 44/48 selected, each in an `audit` slot
# (scripts/gate_slot.py), into private/m/run-NAME. Phase 2's run.sh, with the
# condvar census dropped (no item of this card reaches it) and the slots added.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-aaecabc3c55fbb626
S=$W/docs/reports/rust-side-contract-migration-3/scripts
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
SLOT="python3 $W/scripts/gate_slot.py"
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
$SLOT build --receipt "$O/build.receipt.json" -- sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
$SLOT audit --receipt "$O/opt-in.receipt.json" -- sh "$S/opt-in-current.sh" "$T" "$O/opt-in" "$T/target/release/quirin-audit" "$P"
$SLOT audit --receipt "$O/system.receipt.json" -- sh "$S/system.sh" "$T" "$O/system"
$SLOT audit --receipt "$O/system-loops.receipt.json" -- sh "$S/system-loops.sh" "$T" "$O/system-loops"
echo done > "$O/all.done"
