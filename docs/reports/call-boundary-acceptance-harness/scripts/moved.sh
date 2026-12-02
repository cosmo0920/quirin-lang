#!/bin/sh
# moved.sh -- every moved row and the totals, both routes, base against tip.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a635b846389c58571
S=$W/docs/reports/fb-retry-or6-element-identity/scripts
O=$W/private/moved
mkdir -p "$O"
for r in opt-in system; do
  python3 "$S/moved.py" "$W/private/m/run-base/$r/resource-diagnostics.json" "$W/private/m/run-tip/$r/resource-diagnostics.json" > "$O/$r-moved.jsonl"
  echo "$r moved exit $?"
  tail -1 "$O/$r-moved.jsonl"
  python3 "$S/totals.py" "$W/private/m/run-base/$r/resource-diagnostics.json" > "$O/$r-totals-base.json" 2>&1
  python3 "$S/totals.py" "$W/private/m/run-tip/$r/resource-diagnostics.json" > "$O/$r-totals-tip.json" 2>&1
  python3 "$S/changed_rows.py" "$W/private/m/run-base/$r/resource-diagnostics.json" "$W/private/m/run-tip/$r/resource-diagnostics.json" > "$O/$r-changed.txt" 2>&1
  echo "$r changed exit $? lines $(wc -l < "$O/$r-changed.txt")"
  sha256sum "$W/private/m/run-base/$r/resource-diagnostics.json" "$W/private/m/run-tip/$r/resource-diagnostics.json"
done
