#!/bin/sh
# Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: one timed opt-in current
# run (AUDIT-WALL-TIME-MEASURE's device: NO_SYNC=1 drops the two
# sync-declaring modules; verdicts are not the route's and are not reported)
# of one side tree's release binary over the shared prepared inputs
# (read only), into a fresh private/dw/run-NAME, in an `audit` gate slot.
#
#   sh run.sh NAME SIDE JOBS
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/fq-07
S=$W/private/fq07/scripts
M=$W/private/fq07
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
N=$1
SIDE=$M/$2
J=$3
O=$M/run-$N
# The release binary comes from the side tree, except that
# window-j8 and window-j16t run the window binary over side-tip's contracts, profiles and
# provider packages, so only the binary differs from the tip runs (FQ-07: package
# and contract-bundle digests hash side-tree paths).
BIN=$SIDE/target/release/quirin-audit
case $N in
  window-j8|window-j16t) BIN=$M/side-window/target/release/quirin-audit; SIDE=$M/side-tip ;;
esac
if [ -e "$O" ]; then echo "$O exists; every run gets a fresh path" >&2; exit 2; fi
mkdir -p "$O"
cd "$W" || exit 2
export NO_SYNC=1
python3 scripts/gate_slot.py audit --memory-budget 7G --stall-timeout 8h --receipt "$O/slot.json" -- \
  sh "$S/sampled.sh" "$SIDE" "$O" "$P" "$J" "$BIN" \
  > "$O/slot.log" 2>&1
echo $? > "$O/slot.exit"
