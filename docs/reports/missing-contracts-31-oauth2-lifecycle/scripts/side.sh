#!/bin/sh
# side.sh NAME REV -- git archive REV into private/m/side-NAME (libevent
# submodule cloned in at its pin), build its release quirin-audit under a
# gate_slot build slot, then run the fluent-bit-system route over the
# prepared 1a9b0d532 inputs under an audit slot into private/m/run-NAME.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af9b9967586da8e24
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
N=$1
T=$W/private/m/side-$N
O=$W/private/m/run-$N
rm -rf "$T"
mkdir -p "$T" "$O"
cd "$W" || exit 2
git archive --format=tar "$2" | tar -x -C "$T" || exit 2
echo "$2" > "$O/rev"
git rev-parse "$2" >> "$O/rev"
rmdir "$T/third_party/libevent" 2>/dev/null
git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
cd "$T" || exit 2
sh "$ENV" python3 "$W/scripts/gate_slot.py" build -- sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
sh "$W/docs/reports/missing-contracts-31-oauth2-lifecycle/scripts/system.sh" "$T" "$O"
