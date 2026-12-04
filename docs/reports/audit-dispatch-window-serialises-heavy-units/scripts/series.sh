#!/bin/sh
# Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: the timing-device runs,
# one after another (never two at once): base and tip at 16 jobs, then tip and
# base at 8 jobs.
S=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-afa88caba8c9e9014/private/dw/scripts
sh "$S/run.sh" base-j16 side-base 16
sh "$S/run.sh" tip-j16 side-tip 16
sh "$S/run.sh" tip-j8 side-tip 8
sh "$S/run.sh" base-j8 side-base 8
