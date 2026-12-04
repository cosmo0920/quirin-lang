#!/bin/sh
# Card AUDIT-WALL-TIME-MEASURE: the full opt-in run (series.sh's first run)
# was stopped by its slot's 2 h stall deadline inside the 10p/10q sync
# pre-pass. These runs drop the two sync-declaring modules (NO_SYNC=1, a
# measurement device, not a recommendation) to time everything else, one
# after another: 16 jobs fresh, a checkpoint fill and its --resume rerun,
# then 8 jobs.
S=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-ab987350d1ef432fa/docs/reports/audit-wall-time-measure/scripts
C=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-ab987350d1ef432fa/private/aw/ckpt-nosync
export NO_SYNC=1
sh "$S/run.sh" ns-j16 16
sh "$S/run.sh" ns-ck-fill 16 --checkpoint-dir "$C"
sh "$S/run.sh" ns-ck-resume 16 --checkpoint-dir "$C" --resume
sh "$S/run.sh" ns-j8 8
