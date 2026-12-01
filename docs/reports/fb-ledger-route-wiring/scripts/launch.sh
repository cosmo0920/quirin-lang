#!/bin/sh
# launch.sh ROUTE NAME [on] -- one measurement run through gate_slot.py audit.
# ROUTE is optin or system; NAME is the side tree (base or tip).
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a781ae089e5314643
S=$W/docs/reports/fb-ledger-route-wiring/scripts
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
T=$W/private/m/side-$2
SUFFIX=${3:-off}
O=$W/private/m/$1-$2-$SUFFIX
mkdir -p "$O"
cd "$W" || exit 2
case "$1" in
  optin)
    python3 scripts/gate_slot.py audit --receipt "$O/slot.json" -- \
      sh "$S/opt-in-current.sh" "$T" "$O" "$T/target/release/quirin-audit" "$P" "$3"
    ;;
  system)
    python3 scripts/gate_slot.py audit --receipt "$O/slot.json" -- \
      sh "$S/system.sh" "$T" "$O" "$3"
    ;;
esac
echo $? > "$O/slot.exit"
