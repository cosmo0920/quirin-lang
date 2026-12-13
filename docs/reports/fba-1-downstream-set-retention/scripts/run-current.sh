#!/bin/sh
# Card FBA-1 behaviour measurement (R131-INSTANCE-CONSTRUCTORS' run-current.sh
# pattern): `quirin-audit current` over every unit that defines or calls
# flb_input_downstream_set at Fluent Bit 1a9b0d532.
# usage: run-current.sh TAG ROOT
#   TAG:  output private/measure/run-TAG
#   ROOT: the tree whose providers/ are read at run time: private/measure/base-src
#         (git archive of 56f0bf31b) for the base, the worktree for the change.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fba-1
FB=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
P=$W/private/measure
out=$P/run-$1
mkdir "$out" || exit 2
cd "$2" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 "$W/scripts/gate_slot.py" audit -- \
  timeout 3600 "$P/quirin-audit" current \
  --checkout "$FB/fluent-bit-clang-source" \
  --profile-directory "$2/contract/profiles/fluent-bit" \
  --compile-database "$P/compile_commands.json" \
  --selection "$W/docs/reports/fba-1-downstream-set-retention/run/selection.json" \
  --report "$out/resource-diagnostics.json" \
  > "$out/console.log" 2> "$out/stderr.log"
echo $? > "$out/exit"
cat "$out/exit"
