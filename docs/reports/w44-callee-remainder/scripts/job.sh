#!/bin/sh
# job.sh NAME REV -- W44-CALLEE-REMAINDER: build.sh, then routes.sh in an
# audit slot (scripts/gate_slot.py). Writes private/m/NAME.done with the exit.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a041c13d1959b9b4f
S=$W/docs/reports/w44-callee-remainder/scripts
cd "$W" || exit 2
mkdir -p private/m
sh "$S/build.sh" "$1" "$2" > "private/m/$1.build.out" 2>&1
python3 scripts/gate_slot.py audit --receipt "private/m/$1.receipt.json" -- sh "$S/routes.sh" "$1" > "private/m/$1.log" 2>&1
echo $? > "private/m/$1.done"
