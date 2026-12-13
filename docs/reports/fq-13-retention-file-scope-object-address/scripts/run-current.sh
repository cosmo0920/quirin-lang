#!/bin/sh
# Card FQ-13 behaviour measurement (FBA-1's run-current.sh pattern):
# `quirin-audit current` over src/flb_regex.c at Fluent Bit 1a9b0d532.
# usage: run-current.sh TAG ROOT BINARY
#   TAG:    output private/measure/run-TAG
#   ROOT:   the tree whose providers/ and profiles are read at run time
#   BINARY: the quirin-audit built from that tree (the change is in the binary)
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-13
FB=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
P=$W/private/measure
out=$P/run-$1
mkdir "$out" || exit 2
cd "$2" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 "$W/scripts/gate_slot.py" audit -- \
  timeout 3600 "$3" current \
  --checkout "$FB/fluent-bit-clang-source" \
  --profile-directory "$2/contract/profiles/fluent-bit" \
  --compile-database "$P/compile_commands.json" \
  --selection "$W/docs/reports/fq-13-retention-file-scope-object-address/run/selection.json" \
  --report "$out/resource-diagnostics.json" \
  > "$out/console.log" 2> "$out/stderr.log"
echo $? > "$out/exit"
cat "$out/exit"
