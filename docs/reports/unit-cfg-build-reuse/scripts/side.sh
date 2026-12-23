#!/bin/sh
# side.sh SIDE REV : (re)populate side tree SIDE with REV and build it (one target dir kept)
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af74dc1e2fe9f370a
M=$W/private/ucbr; S=$M/$1; REV=$2
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
mkdir -p "$S" "$M/bin"
find "$S" -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} +
git -C "$W" archive "$REV" | tar -xm -C "$S" || exit 2
echo "$REV" > "$S/SIDE_REV"
cd "$S" || exit 2
python3 "$W/scripts/gate_slot.py" build --receipt "$M/build-$REV.json" -- sh "$ENV" sh -c 'CARGO_PROFILE_RELEASE_DEBUG=line-tables-only cargo build --release --locked -p qcore-audit --bin quirin-audit && python3 providers/package.py checkers' > "$M/build-$REV.log" 2>&1
rc=$?
cp target/release/quirin-audit "$M/bin/quirin-audit-$REV"
echo "build $REV exit $rc" 
exit $rc
