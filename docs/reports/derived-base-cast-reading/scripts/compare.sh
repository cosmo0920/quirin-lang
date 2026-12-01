#!/bin/sh
# compare.sh -- DERIVED-BASE-CAST-READING: totals, moved rows, changed rows and
# the census for base (e1b96cd04), merged base (7d58213a0, "pre") and tip, on
# both routes, from this worktree's private/m runs, into private/m/compare.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a8df2cf1e9735923f
S=$W/docs/reports/derived-base-cast-reading/scripts
M=$W/private/m
C=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-source
O=$M/compare
mkdir -p "$O"
for route in run sys; do
  for side in base pre tip; do
    echo "$route-$side $(cat "$M/$route-$side/exit") $(python3 "$S/totals.py" "$M/$route-$side/resource-diagnostics.json" | tail -1)"
    sha256sum "$M/$route-$side/resource-diagnostics.json"
  done
  python3 "$S/moved.py" "$M/$route-pre/resource-diagnostics.json" "$M/$route-tip/resource-diagnostics.json" > "$O/$route-moved-pre-tip.jsonl"
  python3 "$S/moved.py" "$M/$route-base/resource-diagnostics.json" "$M/$route-tip/resource-diagnostics.json" > "$O/$route-moved-base-tip.jsonl"
  python3 "$S/changed_rows.py" "$M/$route-pre/resource-diagnostics.json" "$M/$route-tip/resource-diagnostics.json" > "$O/$route-changed-pre-tip.txt"
  python3 "$S/census.py" "$M/$route-tip/resource-diagnostics.json" "$C" > "$O/$route-census-tip.txt"
done
