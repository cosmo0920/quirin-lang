#!/bin/sh
# STD-MODULES-LIBC-CONTRACTS: CROSS-UNIT-RELATIONAL-IMPORT's copy, paths changed.
# build.sh NAME TAR -- CROSS-UNIT-RELATIONAL-IMPORT (CROSS-UNIT-OBLIGATION-CARRY's
# copy, paths changed): extract TAR (a `git archive` of the measured revision)
# into private/m/side-NAME (the pinned libevent submodule cloned in) and build
# its release quirin-audit there. FEATURES, when set, is passed to cargo as
# `--features` (the census build only).
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a23f21b8bc38f49bd
N=$1
T=$W/private/m/side-$N
O=$W/private/m/build-$N
mkdir -p "$T" "$O"
tar -x -C "$T" -f "$2" || exit 2
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
if [ -n "$FEATURES" ]; then
  set -- --features "$FEATURES"
else
  set --
fi
python3 "$W/scripts/gate_slot.py" build -- sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh \
  cargo build --release -p qcore-audit --bin quirin-audit "$@" > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
