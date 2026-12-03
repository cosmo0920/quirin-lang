#!/bin/sh
# slot.sh CLASS LOG CMD... -- run CMD through env.sh under a gate_slot slot,
# from this worktree, logging to LOG and writing LOG.exit.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
CLASS=$1; LOG=$2; shift 2
cd "$W" || exit 2
sh "$ENV" python3 "$W/scripts/gate_slot.py" "$CLASS" -- sh "$ENV" "$@" > "$LOG" 2>&1
rc=$?
echo $rc > "$LOG.exit"
echo "exit $rc"
tail -5 "$LOG"
