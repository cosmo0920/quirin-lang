#!/bin/sh
# run.sh NAME REV -- W45-MK-HTTP-ERROR-FD-LEAK (HANDOFF-STORED-RETURN-OBJECT-TYPE's
# run.sh, paths changed, current route only): extract a `git archive` of REV
# into private/m/side-NAME, build its release quirin-audit, then run the
# opt-in current route (--monkey-linked) into private/m/run-NAME/current,
# each step through gate_slot.py. The prepared tree private/fb-046accf6 is
# read only.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a4295ad8712de6cec
S=$W/docs/reports/w45-mk-http-error-fd-leak/scripts
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$T" "$O"
if [ ! -e "$T/Cargo.toml" ]; then git -C "$W" archive "$2" | tar -x -C "$T" || exit 2; fi
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
python3 "$W/scripts/gate_slot.py" build -- sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
python3 "$W/scripts/gate_slot.py" audit -- sh "$S/opt-in-current.sh" "$T" "$O/current" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
echo $? > "$O/current.slot.exit"
