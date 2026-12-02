#!/bin/sh
# run-system.sh NAME -- the second half of run.sh: over private/m/side-NAME
# (already extracted and built by run.sh), run the fluent-bit-system route and
# the fluent-bit-system route with rules 44/48 selected, each in an `audit`
# slot (scripts/gate_slot.py), into private/m/run-NAME.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-aaecabc3c55fbb626
S=$W/docs/reports/rust-side-contract-migration-3/scripts
SLOT="python3 $W/scripts/gate_slot.py"
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
[ -x "$T/target/release/quirin-audit" ] || exit 2
rm -rf "$O/system" "$O/system-loops"
$SLOT audit --receipt "$O/system.receipt.json" -- sh "$S/system.sh" "$T" "$O/system"
$SLOT audit --receipt "$O/system-loops.receipt.json" -- sh "$S/system-loops.sh" "$T" "$O/system-loops"
echo done > "$O/all.done"
