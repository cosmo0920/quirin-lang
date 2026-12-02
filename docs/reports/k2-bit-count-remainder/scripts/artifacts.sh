#!/bin/sh
# artifacts.sh -- write the report's compact measurement artifacts from
# private/k2r/m (raw runs stay there; their SHA-256 digests are recorded).
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a8a0d5dd5eb141120
S=$W/docs/reports/k2-bit-count-remainder/scripts
M=$W/private/k2r/m
A=$W/docs/reports/k2-bit-count-remainder/artifacts
mkdir -p "$A"
for n in base tip; do
  python3 "$S/totals.py" "$M/run-$n/resource-diagnostics.json" > "$A/current-totals-$n.json"
  python3 "$S/totals.py" "$M/sys-$n/resource-diagnostics.json" > "$A/system-totals-$n.json"
done
python3 "$S/moved.py" "$M/run-base/resource-diagnostics.json" "$M/run-tip/resource-diagnostics.json" > "$A/current-moved.jsonl"
python3 "$S/changed_rows.py" "$M/run-base/resource-diagnostics.json" "$M/run-tip/resource-diagnostics.json" > "$A/current-changed.txt"
python3 "$S/moved.py" "$M/sys-base/resource-diagnostics.json" "$M/sys-tip/resource-diagnostics.json" > "$A/system-moved.jsonl"
python3 "$S/changed_rows.py" "$M/sys-base/resource-diagnostics.json" "$M/sys-tip/resource-diagnostics.json" > "$A/system-changed.txt"
python3 "$S/rows.py" "$M/run-base/resource-diagnostics.json" "$M/run-tip/resource-diagnostics.json" > "$A/current-rows.json"
cd "$M" && sha256sum run-base/resource-diagnostics.json run-tip/resource-diagnostics.json \
  sys-base/resource-diagnostics.json sys-tip/resource-diagnostics.json \
  sys-base/system-null.jsonl sys-tip/system-null.jsonl > "$A/raw-sha256.txt"
cat run-base/binary.sha256 run-tip/binary.sha256 | sed "s| $M/| |" > "$A/binaries.sha256"
