#!/bin/sh
# run.sh NAME TAR [system] -- K2-BUILTIN-BIT-COUNTS remainder (after
# K2-CALLER-NONZERO-PRECONDITION's run.sh): extract TAR (a `git archive` of the
# measured revision) into side-NAME (the pinned libevent submodule cloned in),
# build its release quirin-audit in a `build` gate slot, then run the opt-in
# current route (opt-in-current.sh) into run-NAME and, with `system`, the
# fluent-bit-system route (system.sh) into sys-NAME, each in an `audit` slot.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a8a0d5dd5eb141120
S=$W/docs/reports/k2-bit-count-remainder/scripts
N=$1
M=$W/private/k2r/m
T=$M/side-$N
O=$M/run-$N
mkdir -p "$T" "$O"
if [ ! -e "$T/Cargo.toml" ]; then
  tar -x -C "$T" -f "$2" || exit 2
fi
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$W" || exit 2
python3 scripts/gate_slot.py build --receipt "$O/build.slot.json" -- \
  sh -c "cd '$T' && sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo build --release -p qcore-audit --bin quirin-audit" > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
python3 scripts/gate_slot.py audit --memory-budget 7G --receipt "$O/run.slot.json" -- \
  sh "$S/opt-in-current.sh" "$T" "$O" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6 > "$O/slot.log" 2>&1
if [ "$3" = system ]; then
  mkdir -p "$M/sys-$N"
  python3 scripts/gate_slot.py audit --memory-budget 7G --receipt "$M/sys-$N/run.slot.json" -- \
    sh "$S/system.sh" "$T" "$M/sys-$N" > "$M/sys-$N/slot.log" 2>&1
fi
echo done > "$M/$N.done"
