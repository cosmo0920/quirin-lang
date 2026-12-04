#!/bin/sh
# Card AUDIT-WALL-TIME-MEASURE: the audit runs, strictly one after another,
# core figures first: 16 jobs fresh; the checkpointed run that fills a fresh
# checkpoint directory, then its --resume rerun on unchanged inputs; then 8
# and 24 jobs for the scaling curve.
S=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-ab987350d1ef432fa/docs/reports/audit-wall-time-measure/scripts
C=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-ab987350d1ef432fa/private/aw/ckpt
sh "$S/run.sh" j16 16
sh "$S/run.sh" ck-fill 16 --checkpoint-dir "$C"
sh "$S/run.sh" ck-resume 16 --checkpoint-dir "$C" --resume
sh "$S/run.sh" j8 8
sh "$S/run.sh" j24 24
