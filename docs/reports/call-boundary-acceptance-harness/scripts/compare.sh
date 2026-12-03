#!/bin/sh
# compare.sh MANIFEST STEM -- compare run/STEM-{base,tip}.json and write
# run/STEM-result.json and run/STEM.md; the exit goes to private/compare-STEM.exit.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a635b846389c58571
R=$W/docs/reports/call-boundary-acceptance-harness/run
cd "$W" || exit 2
python3 scripts/call_boundary_acceptance.py --manifest "$1" --base "$R/$2-base.json" --tip "$R/$2-tip.json" \
  --markdown "$R/$2.md" > "$R/$2-result.json"
echo $? > "$W/private/compare-$2.exit"
cat "$W/private/compare-$2.exit"
