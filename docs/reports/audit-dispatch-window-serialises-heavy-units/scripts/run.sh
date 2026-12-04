#!/bin/sh
# Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: one timed opt-in current
# run (AUDIT-WALL-TIME-MEASURE's device: NO_SYNC=1 drops the two
# sync-declaring modules; verdicts are not the route's and are not reported)
# of one side tree's release binary over the shared prepared inputs
# (read only), into a fresh private/dw/run-NAME, in an `audit` gate slot.
#
#   sh run.sh NAME SIDE JOBS
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-afa88caba8c9e9014
S=$W/private/dw/scripts
M=$W/private/dw
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
N=$1
SIDE=$M/$2
J=$3
O=$M/run-$N
if [ -e "$O" ]; then echo "$O exists; every run gets a fresh path" >&2; exit 2; fi
mkdir -p "$O"
cd "$W" || exit 2
export NO_SYNC=1
python3 scripts/gate_slot.py audit --memory-budget 7G --stall-timeout 8h --receipt "$O/slot.json" -- \
  sh "$S/sampled.sh" "$SIDE" "$O" "$P" "$J" \
  > "$O/slot.log" 2>&1
echo $? > "$O/slot.exit"
