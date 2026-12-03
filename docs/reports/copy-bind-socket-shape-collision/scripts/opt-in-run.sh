#!/bin/sh
# run.sh NAME REV -- git archive REV into side-NAME (with the pinned libevent
# submodule cloned in), build its release quirin-audit, run the opt-in current
# route into run-NAME through gate_slot's audit class.
# fb-retry-or6-element-identity's run.sh with this card's worktree.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-aff9c2c6a98edc0b6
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
python3 "$W/scripts/gate_slot.py" build -- sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
python3 "$W/scripts/gate_slot.py" audit -- sh "$W/docs/reports/fb-retry-or6-element-identity/scripts/opt-in-current.sh" "$T" "$O" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6 > "$O/slot.log" 2>&1
echo $? > "$O/slot.exit"
