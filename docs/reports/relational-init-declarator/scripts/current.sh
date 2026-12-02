#!/bin/sh
# current.sh NAME -- the opt-in current route for side-NAME (already built),
# with CFL-SDS-PRINTF-SLOT-MOVE-FORMS' opt-in-current.sh (the archived
# opt_in_providers.py path), into run-NAME/current2.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a3bf2aaec75f863c5
S=$W/docs/reports/cfl-sds-printf-slot-move-forms/scripts
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
python3 "$W/scripts/gate_slot.py" audit -- sh "$S/opt-in-current.sh" "$T" "$O/current2" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
echo $? > "$O/current2.slot.exit"
