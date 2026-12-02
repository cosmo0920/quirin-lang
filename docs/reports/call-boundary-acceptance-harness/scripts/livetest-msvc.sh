#!/bin/sh
# livetest-msvc.sh OUTDIR -- no_build_cli with Clang targeting x86_64-pc-windows-msvc.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a635b846389c58571
O=$1
mkdir -p "$O"
cd "$W" || exit 2
PATH="/usr/lib/llvm-21/bin:$PATH" QCORE_CLANG=$W/private/m/scripts/clang-msvc.sh \
  python3 scripts/gate_slot.py build -- \
  cargo test -p qcore-audit --test no_build_cli -- --nocapture > "$O/test.log" 2>&1
echo $? > "$O/exit"
