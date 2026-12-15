#!/bin/sh
# R12H-NARROW: one side's opt-in `current` run (Fluent Bit 046accf6, the
# prepared inputs of the primary checkout) through the shared audit slot.
# FQ-12's run.sh with this card's worktree; the side tree supplies the
# profile, the load path and the checkers, BIN the measured binary.
#   sh run.sh SIDE_TREE BIN OUT
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/r12h
S=$W/docs/reports/r12h-narrow-place-view/scripts
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
SIDE=$(cd "$1" && pwd)
python3 "$W/scripts/gate_slot.py" audit --receipt "$3.slot.json" -- \
  sh "$S/opt-in-current.sh" "$SIDE" "$3" "$2" "$P"
