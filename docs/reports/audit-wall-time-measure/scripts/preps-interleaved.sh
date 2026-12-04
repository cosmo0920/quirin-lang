#!/bin/sh
# Card AUDIT-WALL-TIME-MEASURE: interleaved base/tip prepares into
# equal-length output names (so path-bearing files keep their layout and the
# byte comparison needs no length-changing substitution): base (-j2) and tip
# (host default) alternately, three pairs.
S=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-ab987350d1ef432fa/docs/reports/audit-wall-time-measure/scripts
for i in 1 2 3; do
  sh "$S/prepare.sh" b$i base
  sh "$S/prepare.sh" t$i tip
done
