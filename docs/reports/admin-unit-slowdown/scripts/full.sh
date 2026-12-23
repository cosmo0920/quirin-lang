W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a2b3dd7292a12d929; M=$W/private/aus
until grep -q "^gate " $W/private/gate.log; do sleep 20; done
mkdir -p $M/full; cat /proc/loadavg > $M/full/load.before
python3 $W/scripts/gate_slot.py audit --memory-budget 7G --stall-timeout 4h --receipt $M/full/slot.json -- sh $W/docs/reports/audit-wall-time-measure/scripts/opt-in-current.sh $M/base $M/full/current $M/bin/quirin-audit-tip /home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532 3 > $M/full/slot.log 2>&1
echo $? > $M/full/exit; cat /proc/loadavg > $M/full/load.after
