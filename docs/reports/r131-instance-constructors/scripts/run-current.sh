#!/bin/sh
# Card R131-INSTANCE-CONSTRUCTORS behaviour parity (R130-INSTANCE-TRAIT's
# script with this card's worktree; the database is make_db.py's output over
# run/selection.json's files, from R130-INSTANCE-TRAIT's scripts/make_db.py).
# usage: run-current.sh TAG ROOT
#   TAG:  binary private/parity/quirin-audit-TAG, output private/parity/run-TAG
#   ROOT: the tree the binary was built from (its providers/ are read at run
#         time): private/base-src for the base, the worktree for the change.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a725c8d92a248b770
FB=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
P=$W/private/parity
out=$P/run-$1
mkdir "$out" || exit 2
cd "$2" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 "$W/scripts/gate_slot.py" audit -- \
  timeout 3600 "$P/quirin-audit-$1" current \
  --checkout "$FB/fluent-bit-clang-source" \
  --profile-directory "$2/contract/profiles/fluent-bit" \
  --compile-database "$P/compile_commands.json" \
  --selection "$W/docs/reports/r131-instance-constructors/run/selection.json" \
  --report "$out/resource-diagnostics.json" \
  > "$out/console.log" 2> "$out/stderr.log"
echo $? > "$out/exit"
cat "$out/exit"
