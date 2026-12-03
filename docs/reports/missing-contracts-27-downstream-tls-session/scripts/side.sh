#!/bin/sh
# side.sh NAME TAR -- extract TAR (a `git archive` of the measured revision)
# into private/mc27/side-NAME with the pinned libevent submodule cloned in,
# build its release quirin-audit, and run the fluent-bit-system route
# (system.sh) into private/mc27/run-NAME. Run it through scripts/gate_slot.py.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a53249e5f78c7af76
N=$1
T=$W/private/mc27/side-$N
O=$W/private/mc27/run-$N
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
[ "$(cat "$O/build.exit")" = 0 ] || exit 3
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
sh "$W/docs/reports/missing-contracts-27-downstream-tls-session/scripts/system.sh" "$T" "$O/system"
exit "$(cat "$O/system/exit")"
