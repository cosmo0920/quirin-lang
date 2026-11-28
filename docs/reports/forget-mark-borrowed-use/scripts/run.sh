#!/bin/sh
# run.sh NAME TAR [census] [system] -- extract TAR (a `git archive` of the
# measured revision) into private/fmb/side-NAME, build its release
# quirin-audit, and run the opt-in current route into private/fmb/run-NAME;
# with `census` the binary is built with qcore-c-gateway/indirect-census and
# QCORE_FORGET_USE_CENSUS names run-NAME/forget-use-census.jsonl. With
# `system` as the fourth argument the fluent-bit-system route (system.sh) runs
# next, into private/fmb/system-NAME, from the same side tree and binary.
# FORGET-PUBLISHED-STALE-MARK's run.sh, reused by card FORGET-MARK-BORROWED-USE
# with this worktree.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a73aa54bec585104f
N=$1
T=$W/private/fmb/side-$N
O=$W/private/fmb/run-$N
mkdir -p "$T" "$O"
tar -x -C "$T" -f "$2" || exit 2
# The pinned libevent submodule, from `git -C third_party/libevent archive HEAD`.
mkdir -p "$T/third_party/libevent"
tar -x -C "$T/third_party/libevent" -f "$W/private/fmb/libevent.tar" || exit 2
cd "$T" || exit 2
FEATURES=
if [ "$3" = census ]; then
  FEATURES="--features qcore-c-gateway/indirect-census"
  QCORE_FORGET_USE_CENSUS="$O/forget-use-census.jsonl"
  export QCORE_FORGET_USE_CENSUS
fi
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo build --release -p qcore-audit --bin quirin-audit $FEATURES > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
sh "$W/docs/reports/forget-mark-borrowed-use/scripts/opt-in-current.sh" "$T" "$O" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
if [ "$4" = system ]; then
  sh "$W/docs/reports/forget-mark-borrowed-use/scripts/system.sh" "$T" "$W/private/fmb/system-$N"
fi
