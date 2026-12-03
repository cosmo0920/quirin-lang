#!/bin/sh
# record-msvc.sh BIN WORK OUT -- record the fixture report with BIN, Clang
# targeting x86_64-pc-windows-msvc (LLP64).
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a635b846389c58571
cd "$W" || exit 2
PATH="/usr/lib/llvm-21/bin:$PATH" QCORE_CLANG=$W/private/m/scripts/clang-msvc.sh \
  python3 scripts/call_boundary_acceptance.py record \
  --quirin-audit "$1" --manifest contract/acceptance/call-boundary/manifest.json --work "$2" --out "$3"
echo $? > "$3.exit"
