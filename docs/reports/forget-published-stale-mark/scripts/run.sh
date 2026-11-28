#!/bin/sh
# run.sh NAME TAR [census] -- extract TAR (a `git archive` of the measured
# revision) into private/fps/side-NAME, build its release quirin-audit, and run
# the opt-in current route into private/fps/run-NAME; with `census` the binary
# is built with qcore-c-gateway/indirect-census and QCORE_MARK_CENSUS names
# run-NAME/mark-census.jsonl. SETTLED-LEAK-MARK-LEAFLESS's run.sh, reused by
# card FORGET-PUBLISHED-STALE-MARK with this worktree. With `system` as the
# fourth argument the fluent-bit-system route (system.sh) runs next, into
# private/fps/system-NAME, from the same side tree and binary.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0f52afa98a6f1e68
N=$1
T=$W/private/fps/side-$N
O=$W/private/fps/run-$N
mkdir -p "$T" "$O"
tar -x -C "$T" -f "$2" || exit 2
# The pinned libevent submodule, from `git -C third_party/libevent archive HEAD`.
mkdir -p "$T/third_party/libevent"
tar -x -C "$T/third_party/libevent" -f "$W/private/fps/libevent.tar" || exit 2
cd "$T" || exit 2
FEATURES=
if [ "$3" = census ]; then
  FEATURES="--features qcore-c-gateway/indirect-census"
  QCORE_MARK_CENSUS="$O/mark-census.jsonl"
  export QCORE_MARK_CENSUS
fi
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo build --release -p qcore-audit --bin quirin-audit $FEATURES > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
sh "$W/docs/reports/forget-published-stale-mark/scripts/opt-in-current.sh" "$T" "$O" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
if [ "$4" = system ]; then
  sh "$W/docs/reports/forget-published-stale-mark/scripts/system.sh" "$T" "$W/private/fps/system-$N"
fi
