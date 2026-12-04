#!/bin/sh
# Card AUDIT-WALL-TIME-MEASURE: one timed `quirin-audit prepare` of Fluent Bit
# 1a9b0d53 (the revision main's contracts are pinned to) into a fresh
# private/aw/prep-NAME, in a `short` gate slot, with every stderr line
# timestamped (timed.py). The side tree is the repository the binary reads
# profiles from.
#
#   sh prepare.sh NAME SIDE [BUILD-JOBS]
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-ab987350d1ef432fa
S=$W/docs/reports/audit-wall-time-measure/scripts
M=$W/private/aw
N=$1
T=$M/side-$2
P=$M/prep-$N
REV=1a9b0d532ff372562f215e69d83555599bbaa06e
if [ -e "$P" ]; then echo "$P exists; every run gets a fresh path" >&2; exit 2; fi
set -- "$T/target/release/quirin-audit" prepare \
  --fluent-bit /home/cosmo/Documents/GitHub/fluent-bit --revision "$REV" \
  --output "$P" --clang /usr/lib/llvm-21/bin/clang --clangxx /usr/lib/llvm-21/bin/clang++ \
  ${3:+--build-jobs "$3"}
mkdir -p "$M/logs"
cd "$W" || exit 2
python3 scripts/gate_slot.py short --receipt "$M/logs/prep-$N.slot.json" -- \
  sh -c "cd '$T' && sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 '$S/timed.py' '$M/logs/prep-$N' -- \"\$@\"" sh "$@" \
  > "$M/logs/prep-$N.slot.log" 2>&1
echo $? > "$M/logs/prep-$N.exit"
