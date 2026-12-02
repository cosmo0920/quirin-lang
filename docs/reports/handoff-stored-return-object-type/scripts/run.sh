#!/bin/sh
# run.sh NAME TAR -- HANDOFF-STORED-RETURN-OBJECT-TYPE (copied from RELATIONAL-STORED-RETURN-OBJECT-TYPE, which copied
# RELATIONAL-INIT-DECLARATOR's run.sh, paths changed): extract TAR (a
# `git archive` of the revision measured) into side-NAME, build its release
# quirin-audit, then run the opt-in current route (CFL-SDS-PRINTF-SLOT-MOVE-
# FORMS' opt-in-current.sh) and the fluent-bit-system route
# (FB-RETRY-OR6-ELEMENT-IDENTITY's system.sh) into run-NAME, each through
# gate_slot.py.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a7a9d5693b5946ef7
C=$W/docs/reports/cfl-sds-printf-slot-move-forms/scripts
S=$W/docs/reports/fb-retry-or6-element-identity/scripts
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$T" "$O"
if [ ! -e "$T/Cargo.toml" ]; then tar -x -C "$T" -f "$2" || exit 2; fi
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
python3 "$W/scripts/gate_slot.py" build -- sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
python3 "$W/scripts/gate_slot.py" audit -- sh "$C/opt-in-current.sh" "$T" "$O/current" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
echo $? > "$O/current.slot.exit"
python3 "$W/scripts/gate_slot.py" audit -- sh "$S/system.sh" "$T" "$O/system"
echo $? > "$O/system.slot.exit"
