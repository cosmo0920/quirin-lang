#!/bin/sh
# FQ-27: one side's opt-in `current` run (Fluent Bit 046accf6, the prepared
# inputs FQ-12 measured on) through the shared audit slot. FQ-12's run.sh
# with this card's paths.
#   sh run.sh SIDE_TREE OUT
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-27
S=$W/docs/reports/fq-27-loop-null-store-after-release/scripts
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
SIDE=$(cd "$1" && pwd)
python3 "$W/scripts/gate_slot.py" audit --receipt "$2.slot.json" -- \
  sh "$S/opt-in-current.sh" "$SIDE" "$2" "$SIDE/target/release/quirin-audit" "$P"
