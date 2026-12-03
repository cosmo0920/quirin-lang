#!/bin/sh
# moved.sh ROUTE -- moved rows, totals and changed leaves, base against tip, for ROUTE (opt-in|system).
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
S=$W/docs/reports/fb-retry-or6-element-identity/scripts
A=$W/docs/reports/archive
O=$W/private/moved
mkdir -p "$O"
r=$1
B=$W/private/m/run-base/$r/resource-diagnostics.json
T=$W/private/m/run-tip/$r/resource-diagnostics.json
echo "exits base $(cat $W/private/m/run-base/$r/exit) tip $(cat $W/private/m/run-tip/$r/exit)"
python3 "$S/moved.py" "$B" "$T" > "$O/$r-moved.jsonl"; echo "moved exit $?"; tail -1 "$O/$r-moved.jsonl"
python3 "$S/totals.py" "$B" > "$O/$r-totals-base.json" 2>&1; python3 "$S/totals.py" "$T" > "$O/$r-totals-tip.json" 2>&1
cat "$O/$r-totals-base.json" "$O/$r-totals-tip.json" | head -20
python3 "$S/changed_rows.py" "$B" "$T" > "$O/$r-changed.txt" 2>&1; echo "changed exit $? lines $(wc -l < "$O/$r-changed.txt")"
head -5 "$O/$r-changed.txt"
sha256sum "$B" "$T"
