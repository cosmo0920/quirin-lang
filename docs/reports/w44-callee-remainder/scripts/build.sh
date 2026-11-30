#!/bin/sh
# build.sh NAME REV -- W44-CALLEE-REMAINDER: W44's run.sh, first half.
# Extract a `git archive` of REV into private/m/side-NAME (with the pinned
# libevent submodule cloned in) and build its release quirin-audit, outside
# an audit slot; routes.sh then runs both routes inside one.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a041c13d1959b9b4f
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
mkdir -p "$T" "$O"
git -C "$W" archive "$2" | tar -x -C "$T" || exit 2
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
