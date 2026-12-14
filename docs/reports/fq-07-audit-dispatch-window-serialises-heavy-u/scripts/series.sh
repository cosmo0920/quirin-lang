#!/bin/sh
# FQ-07: the timing-device runs, one after another (never two at once):
# window (pre-change admission) and tip at 16 jobs, then tip and window at 8.
S=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-07/private/fq07/scripts
sh "$S/run.sh" window-j16 side-window 16
sh "$S/run.sh" tip-j16 side-tip 16
sh "$S/run.sh" tip-j8 side-tip 8
sh "$S/run.sh" window-j8 side-window 8
touch /home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-07/private/fq07/series.done
