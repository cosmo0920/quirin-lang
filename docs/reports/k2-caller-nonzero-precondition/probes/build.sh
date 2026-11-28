#!/bin/sh
# build.sh NAME -- build the k2_no_typed_access test binary (no run) with the
# gate's test-link config; log and exit under private/k2cn/.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a86965a26d598f628
cd "$W" || exit 2
mkdir -p "$W/private/k2cn"
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo test \
  --config build.incremental=false \
  --config "build.rustc-wrapper=\"$W/scripts/rustc_test_dylib.py\"" \
  -p qcore-c-gateway --test k2_no_typed_access --no-run > "$W/private/k2cn/$1.log" 2>&1
echo $? > "$W/private/k2cn/$1.exit"
cat "$W/private/k2cn/$1.exit"
grep -o 'Executable.*' "$W/private/k2cn/$1.log" | tail -1
