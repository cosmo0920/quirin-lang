#!/bin/sh
# run.sh NAME -- build side-NAME's release quirin-audit, then run the opt-in
# current and fluent-bit-system routes into run-NAME/{opt-in,system}.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$O"
cd "$T" || exit 2
sh "$ENV" python3 "$T/scripts/gate_slot.py" build -- sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
[ "$(cat "$O/build.exit")" = 0 ] || exit 3
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
sh "$W/private/m/scripts/opt-in-current.sh" "$T" "$O/opt-in" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6 &
A=$!
sh "$W/private/m/scripts/system.sh" "$T" "$O/system" &
B=$!
wait $A
wait $B
echo done > "$O/all.done"
