#!/bin/sh
# FQ-07: the remaining timing-device runs after tip-j8 (started by series.sh,
# which was stopped after it so that the clean 16-job comparison runs first):
# the window binary over side-tip's tree at 16 jobs, then at 8 jobs.
M=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-07/private/fq07
while [ ! -e "$M/run-tip-j8/slot.exit" ]; do sleep 60; done
sh "$M/scripts/run.sh" window-j16t side-tip 16
sh "$M/scripts/run.sh" window-j8 side-tip 8
touch "$M/series3.done"
