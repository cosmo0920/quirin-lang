#!/bin/sh
# STD-MODULES-LIBC-CONTRACTS: CROSS-UNIT-RELATIONAL-IMPORT's copy, paths changed.
# measure.sh NAME -- CROSS-UNIT-RELATIONAL-IMPORT (CROSS-UNIT-OBLIGATION-CARRY's
# copy, paths changed): both routes over side-NAME's release binary, each in an
# audit slot: the opt-in current route (opt-in-current.sh here) and the
# fluent-bit-system route (FB-RETRY-OR6-ELEMENT-IDENTITY's system.sh, the
# eight-home link map), into private/m/run-NAME/{current,system}. CENSUS, when
# set, names the relational-home census stream (a census build only).
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a23f21b8bc38f49bd
S=$W/docs/reports/std-modules-libc-contracts/scripts
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$O"
if [ -n "$CENSUS" ]; then
  export QCORE_RELATIONAL_HOME_CENSUS="$O/current-census.jsonl"
fi
python3 "$W/scripts/gate_slot.py" audit -- sh "$W/docs/reports/std-modules-libc-contracts/scripts/opt-in-current.sh" "$T" "$O/current" \
  "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
echo $? > "$O/current.slot-exit"
if [ -n "$CENSUS" ]; then
  export QCORE_RELATIONAL_HOME_CENSUS="$O/system-census.jsonl"
fi
python3 "$W/scripts/gate_slot.py" audit -- sh "$S/system.sh" "$T" "$O/system"
echo $? > "$O/system.slot-exit"
