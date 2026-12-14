#!/bin/sh
# FQ-12: one side's opt-in `current` run (Fluent Bit 046accf6, the prepared
# inputs the follow-up was measured on) through the shared audit slot.
#   sh run.sh SIDE_TREE OUT
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-12
S=$W/docs/reports/fq-12-cg10-w44-typedef-defining-base-actual/scripts
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
SIDE=$(cd "$1" && pwd)
python3 "$W/scripts/gate_slot.py" audit --receipt "$2.slot.json" -- \
  sh "$S/opt-in-current.sh" "$SIDE" "$2" "$SIDE/target/release/quirin-audit" "$P"
