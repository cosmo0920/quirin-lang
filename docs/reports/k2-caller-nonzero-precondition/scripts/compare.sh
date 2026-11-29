#!/bin/sh
# compare.sh ROUTE -- totals, moved rows and changed rows of base vs tip for
# ROUTE (run: opt-in current; sys: fluent-bit-system), into private/k2cn/m.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a86965a26d598f628
S=$W/docs/reports/k2-caller-nonzero-precondition/scripts
M=$W/private/k2cn/m
R=$1
for n in base tip; do
  echo "$R-$n exit=$(cat $M/$R-$n/exit) $(cat $M/$R-$n/started $M/$R-$n/finished | tr '\n' ' ')"
  python3 "$S/totals.py" "$M/$R-$n/resource-diagnostics.json"
done
python3 "$S/moved.py" "$M/$R-base/resource-diagnostics.json" "$M/$R-tip/resource-diagnostics.json" > "$M/$R-moved.jsonl"
cut -c1-1500 "$M/$R-moved.jsonl"
python3 "$S/changed_rows.py" "$M/$R-base/resource-diagnostics.json" "$M/$R-tip/resource-diagnostics.json" > "$M/$R-changed.txt"
cut -c1-1200 "$M/$R-changed.txt"
