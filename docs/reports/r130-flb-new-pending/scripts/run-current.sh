#!/bin/sh
# usage: run-current.sh TAG   (binary private/parity/quirin-audit-TAG)
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a35aab62d7edd3da2
FB=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
P=$W/private/parity
out=$P/run-$1
mkdir "$out" || exit 2
cd "$W" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 scripts/gate_slot.py audit -- \
  timeout 3600 "$P/quirin-audit-$1" current \
  --checkout "$FB/fluent-bit-clang-source" \
  --profile-directory "$W/contract/profiles/fluent-bit" \
  --compile-database "$P/compile_commands.json" \
  --selection "$P/selection.json" \
  --report "$out/resource-diagnostics.json" \
  > "$out/console.log" 2> "$out/stderr.log"
echo $? > "$out/exit"
cat "$out/exit"
