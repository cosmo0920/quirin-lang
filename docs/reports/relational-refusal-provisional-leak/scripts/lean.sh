#!/bin/sh
# lean.sh LOG TARGET... -- lake build TARGETs in proof/ under a lean slot.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
LOG=$1; shift
cd "$W/proof" || exit 2
sh "$ENV" python3 "$W/scripts/gate_slot.py" lean -- sh "$ENV" lake build "$@" > "$LOG" 2>&1
rc=$?
echo $rc > "$LOG.exit"
echo "exit $rc"
tail -30 "$LOG"
