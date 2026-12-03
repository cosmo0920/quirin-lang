#!/bin/sh
# extract.sh ROUTE STEM -- extract the corpus manifest's rows from both sides' full reports into
# the harness run dir and compare.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
R=$W/docs/reports/call-boundary-acceptance-harness/run
M=$W/contract/acceptance/call-boundary/corpus/$2.json
cd "$W" || exit 2
for side in base tip; do
  python3 scripts/call_boundary_acceptance.py extract --report "$W/private/m/run-$side/$1/resource-diagnostics.json" \
    --manifest "$M" --out "$R/$2-$side.json"
  echo "extract $side exit $?"
done
sh "$W/private/m/compare.sh" "$M" "$R/$2-base.json" "$R/$2-tip.json" "$R/$2"
