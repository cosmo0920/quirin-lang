#!/bin/sh
# measure.sh -- card FQ-64 (NULL-MEMBER-WHOLE-OBJECT-WRITES). The pinned
# corpus route (eight-home, 66910c10; the only live route that analyses
# librdkafka's internals) on two directory sides, each a `git archive` tree
# of its revision under private/fq64/side-NAME (libevent cloned at the pinned
# commit), so nothing the worktree does meanwhile (a gate's Lean build, a
# Python cache) changes a side's input identity. Each tree builds its release
# quirin-audit and runs `providers/package.py checkers`; then the tip tree's
# measure plugin compares the two (`--mirror never`: the live compile
# databases already spell the canonical inputs, so no side needs a mount
# namespace, which this host refuses). The null rows land in each side's
# route directory as corpus-null.jsonl (QCORE_NULL_PROPERTY);
# null_compare.py compares them and the fold sections.
#
#   sh measure.sh BASE TIP
#
# As run (see the report): the plugin queues both sides' routes at once,
# which would hold two audit slots, so the tip's route was stopped while
# queued, the base route completed, and the tip was measured in a second
# run against it: `--side base=run:$D/measure/sides/base --side
# tip=$D/side-tip --output $D/measure-2` (otherwise the same command).
set -u
W=$(cd "$(dirname "$0")/../../../.." && pwd)
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
INPUTS=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
D=$W/private/fq64
mkdir -p "$D"
side() {
  T=$D/side-$1
  if [ ! -e "$T/Cargo.toml" ]; then
    mkdir -p "$T"
    git -C "$W" archive "$2" | tar -x -C "$T" || exit 2
    rmdir "$T/third_party/libevent" 2>/dev/null
    git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
    git -C "$T/third_party/libevent" -c advice.detachedHead=false checkout -q \
      "$(git -C "$W" rev-parse "$2:third_party/libevent")" || exit 2
  fi
  (cd "$T" && python3 "$W/scripts/gate_slot.py" build -- \
    sh "$ENV" cargo build --release -p qcore-audit -p quirin-audit-plugin-measure) \
    > "$D/build-$1.log" 2>&1 || exit 3
  (cd "$T" && python3 "$W/scripts/gate_slot.py" build -- \
    sh "$ENV" python3 providers/package.py checkers --audit-bin "$T/target/release/quirin-audit") \
    > "$D/checkers-$1.log" 2>&1 || exit 4
  sha256sum "$T/target/release/quirin-audit" >> "$D/binaries.sha256"
}
side base "$1"
side tip "$2"
cd "$D/side-tip" || exit 2
sh "$ENV" target/release/quirin-audit --plugin-path target/release --output "$D/measure" \
  --timeout-ms 36000000 measure \
  --inputs crates/quirin-audit-plugin-measure/inputs/live.json \
  --inputs-base "$INPUTS" --repository "$W" --routes corpus --mirror never \
  --side base="$D/side-base" --side tip="$D/side-tip" \
  --declared "$W/docs/reports/fq-64-null-member-whole-object-writes/PREDICTION.md" \
  > "$D/measure.log" 2>&1
echo $? > "$D/measure.exit"
