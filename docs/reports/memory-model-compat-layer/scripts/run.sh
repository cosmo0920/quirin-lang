#!/bin/sh
# run.sh NAME REV -- MEMORY-MODEL-COMPAT-LAYER: FB-MBL-PINNED-BODIES' run.sh
# with this worktree's paths. `git archive` REV into private/m/side-NAME with
# the pinned libevent submodule, build its release quirin-audit (gate_slot
# build class), then run the fluent-bit-system route into run-NAME/system and
# the opt-in current --monkey-linked route into run-NAME/optin, each in a
# gate_slot audit slot, with FB-RETRY-OR6-ELEMENT-IDENTITY's system.sh and
# FB-MBL-PINNED-BODIES' opt-in-current.sh unchanged.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a77e0c0a85ff84d02
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
SLOT="sh $ENV python3 $W/scripts/gate_slot.py"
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
$SLOT build -- cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
$SLOT audit -- sh "$W/docs/reports/fb-retry-or6-element-identity/scripts/system.sh" "$T" "$O/system"
$SLOT audit -- sh "$W/docs/reports/fb-mbl-pinned-bodies/scripts/opt-in-current.sh" "$T" "$O/optin" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
echo done > "$O/done"
