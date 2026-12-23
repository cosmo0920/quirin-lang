#!/bin/sh
# timings.sh ROUND: base and tip over each unit alone, one after another, each
# started when no other gate slot is held and the 1-minute load is under 2.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af74dc1e2fe9f370a
M=$W/private/ucbr; R=$1
for U in rdkafka_admin rdkafka_mock_handlers rdkafka_metadata; do
 for B in base tip; do
  N=$B-$U-$R; [ -e "$M/run-$N" ] && continue
  while python3 "$W/scripts/gate_slot.py" status | grep -q '^pid' || [ "$(cut -d. -f1 /proc/loadavg)" -ge 2 ]; do sleep 20; done
  (while :; do echo "$(date +%s) $(cut -d' ' -f1-3 /proc/loadavg)"; sleep 60; done > "$M/load-$N") & L=$!
  JOBS=3 sh "$M/scripts/probe.sh" "$N" "$B" base "$U.c" > /dev/null
  kill $L
 done
 python3 "$M/scripts/cmp.py" "$M/run-base-$U-$R" "$M/run-tip-$U-$R" base tip > "$M/cmp-$U-$R" 2>&1
done
echo done > "$M/timings-$R.done"
