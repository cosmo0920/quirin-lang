#!/bin/sh
# Card AUDIT-WALL-TIME-MEASURE: one opt-in current run of the tip binary over
# the tip-prepared inputs into a fresh private/aw/run-NAME, in an `audit` gate
# slot (7 GiB admission; the job count is the run's own --jobs, which the slot
# does not cap because the slot runs this wrapper, as every card's opt-in run
# does). Runs are started one after another, never two at once.
#
#   sh run.sh NAME JOBS [CURRENT-ARGS...]
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-ab987350d1ef432fa
S=$W/docs/reports/audit-wall-time-measure/scripts
M=$W/private/aw
N=$1
J=$2
shift 2
O=$M/run-$N
if [ -e "$O" ]; then echo "$O exists; every run gets a fresh path" >&2; exit 2; fi
mkdir -p "$O"
cd "$W" || exit 2
python3 scripts/gate_slot.py audit --memory-budget 7G --receipt "$O/slot.json" -- \
  sh "$S/opt-in-current.sh" "$M/side-tip" "$O" "$M/side-tip/target/release/quirin-audit" "$M/prep-tip" "$J" "$@" \
  > "$O/slot.log" 2>&1
echo $? > "$O/slot.exit"
