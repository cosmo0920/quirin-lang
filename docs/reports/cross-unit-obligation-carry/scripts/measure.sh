#!/bin/sh
# measure.sh NAME -- both routes over side-NAME's release binary, each in an
# audit slot: the opt-in current route (FB-RETRY-OR6-ELEMENT-IDENTITY's
# opt-in-current.sh) and the fluent-bit-system route (its system.sh, the
# eight-home link map), into private/m/run-NAME/{current,system}.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a359412966b335edc
S=$W/docs/reports/fb-retry-or6-element-identity/scripts
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$O"
python3 "$W/scripts/gate_slot.py" audit -- sh "$W/docs/reports/cross-unit-obligation-carry/scripts/opt-in-current.sh" "$T" "$O/current" \
  "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
echo $? > "$O/current.slot-exit"
python3 "$W/scripts/gate_slot.py" audit -- sh "$S/system.sh" "$T" "$O/system"
echo $? > "$O/system.slot-exit"
