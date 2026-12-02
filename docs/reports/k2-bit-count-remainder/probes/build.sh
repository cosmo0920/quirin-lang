#!/bin/sh
# build.sh NAME [TREE] -- build the k2_no_typed_access test binary (no run) of
# TREE (default: the worktree; the base probe used private/k2r/probe-tree, a
# `git archive` of the base with zz_probe.rs.txt appended to the test file)
# with the gate's test-link config and the worktree's target directory, in a
# `build` gate slot; log and exit under private/k2r/.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a8a0d5dd5eb141120
T=${2:-$W}
mkdir -p "$W/private/k2r"
cd "$W" || exit 2
python3 scripts/gate_slot.py build --receipt "$W/private/k2r/$1.slot.json" -- \
  sh -c "cd '$T' && CARGO_TARGET_DIR='$W/target' sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo test \
  --config build.incremental=false \
  --config 'build.rustc-wrapper=\"$W/scripts/rustc_test_dylib.py\"' \
  -p qcore-c-gateway --test k2_no_typed_access --no-run" > "$W/private/k2r/$1.log" 2>&1
echo $? > "$W/private/k2r/$1.exit"
cat "$W/private/k2r/$1.exit"
grep -o 'Executable.*' "$W/private/k2r/$1.log" | tail -1
