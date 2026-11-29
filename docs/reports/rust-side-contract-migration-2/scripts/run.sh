#!/bin/sh
# run.sh NAME TAR -- extract TAR (a `git archive` of the measured revision)
# into private/m/side-NAME (with the pinned libevent submodule cloned in),
# build its release quirin-audit and the condvar census example, then run the
# condvar census, the opt-in current route and the fluent-bit-system route
# into private/m/run-NAME. FB-RETRY-OR6-ELEMENT-IDENTITY's run.sh with this
# card's worktree and the census added.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af11054b565658e40
S=$W/docs/reports/rust-side-contract-migration-2/scripts
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$T" "$O"
tar -x -C "$T" -f "$2" || exit 2
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sh "$ENV" cargo build --release -p quirin-source-analysis --example condvar_join_census > "$O/build-census.log" 2>&1
echo $? > "$O/build-census.exit"
sha256sum "$T/target/release/quirin-audit" "$T/target/release/examples/condvar_join_census" > "$O/binary.sha256"
sh "$S/condvar.sh" "$T" "$O/condvar"
sh "$S/opt-in-current.sh" "$T" "$O/opt-in" "$T/target/release/quirin-audit" "$P"
sh "$S/system.sh" "$T" "$O/system"
echo done > "$O/all.done"
