#!/bin/sh
# moved_row.sh: base and change over the one unit with a moved row, sync modules kept.
M=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af74dc1e2fe9f370a/private/ucbr
until [ -e $M/timings-3.done ]; do sleep 20; done
for B in base tip; do NO_SYNC=0 JOBS=3 sh $M/scripts/probe.sh $B-mock-sync $B base rdkafka_mock.c > /dev/null; done
python3 $M/scripts/cmp.py $M/run-base-mock-sync $M/run-tip-mock-sync base tip > $M/cmp-mock-sync 2>&1
python3 $M/scripts/rows.py $M/run-base-mock-sync/resource-diagnostics.json $M/run-tip-mock-sync/resource-diagnostics.json > $M/rows-mock-sync 2>&1
