#!/bin/sh
# measure.sh -- card FQ-64 (NULL-MEMBER-WHOLE-OBJECT-WRITES). The pinned
# corpus route (eight-home, 66910c10; the only live route that analyses
# librdkafka's internals) on two directory sides: BASE as a `git archive`
# tree under private/fq64/side-base (its libevent cloned at the pinned
# commit) and this worktree as the tip. Each tree builds its release
# quirin-audit and runs `providers/package.py checkers`; then the measure
# plugin compares the two (`--mirror never`: the live compile databases
# already spell the canonical inputs, so no side needs a mount namespace,
# which this host refuses). The null rows land in each side's route
# directory as corpus-null.jsonl (QCORE_NULL_PROPERTY) and the fold in the
# report's summary; scripts/null_compare.py compares them.
#
#   sh measure.sh BASE
set -u
W=$(cd "$(dirname "$0")/../../../.." && pwd)
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
INPUTS=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
D=$W/private/fq64
BASE=$1
mkdir -p "$D"
T=$D/side-base
if [ ! -e "$T/Cargo.toml" ]; then
  mkdir -p "$T"
  git -C "$W" archive "$BASE" | tar -x -C "$T" || exit 2
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q "$(git -C "$W" rev-parse "$BASE:third_party/libevent")" || exit 2
fi
for side in "$T" "$W"; do
  (cd "$side" && python3 "$W/scripts/gate_slot.py" build -- \
    sh "$ENV" cargo build --release -p qcore-audit -p quirin-audit-plugin-measure) \
    > "$D/build-$(basename "$side").log" 2>&1 || exit 3
  (cd "$side" && python3 "$W/scripts/gate_slot.py" build -- \
    sh "$ENV" python3 providers/package.py checkers --audit-bin "$side/target/release/quirin-audit") \
    > "$D/checkers-$(basename "$side").log" 2>&1 || exit 4
  sha256sum "$side/target/release/quirin-audit" >> "$D/binaries.sha256"
done
cd "$W" || exit 2
sh "$ENV" target/release/quirin-audit --plugin-path target/release --output "$D/measure" \
  --timeout-ms 36000000 measure \
  --inputs crates/quirin-audit-plugin-measure/inputs/live.json \
  --inputs-base "$INPUTS" --routes corpus --mirror never \
  --side base="$T" --side tip="$W" \
  --declared docs/reports/fq-64-null-member-whole-object-writes/PREDICTION.md \
  > "$D/measure.log" 2>&1
echo $? > "$D/measure.exit"
