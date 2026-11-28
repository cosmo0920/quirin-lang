#!/bin/sh
# artifacts.sh -- write the report's compact measurement artifacts.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a86965a26d598f628
S=$W/docs/reports/k2-caller-nonzero-precondition/scripts
M=$W/private/k2cn/m
A=$W/docs/reports/k2-caller-nonzero-precondition/artifacts
mkdir -p "$A" "$W/docs/reports/k2-caller-nonzero-precondition/integration"
for n in base tip; do
  python3 "$S/totals.py" "$M/run-$n/resource-diagnostics.json" > "$A/current-totals-$n.json"
  python3 "$S/totals.py" "$M/sys-$n/resource-diagnostics.json" > "$A/system-totals-$n.json"
done
cp "$M/run-moved.jsonl" "$A/current-moved.jsonl"
cp "$M/run-changed.txt" "$A/current-changed.txt"
cp "$M/sys-moved.jsonl" "$A/system-moved.jsonl"
cp "$M/sys-changed.txt" "$A/system-changed.txt"
python3 "$S/rows.py" "$M/run-base/resource-diagnostics.json" "$M/run-tip/resource-diagnostics.json" > "$A/current-rows.json"
cd "$M" && sha256sum run-base/resource-diagnostics.json run-tip/resource-diagnostics.json \
  sys-base/resource-diagnostics.json sys-tip/resource-diagnostics.json \
  sys-base/system-null.jsonl sys-tip/system-null.jsonl > "$A/raw-sha256.txt"
cat run-base/binary.sha256 run-tip/binary.sha256 | sed "s| $M/| |" > "$A/binaries.sha256"
