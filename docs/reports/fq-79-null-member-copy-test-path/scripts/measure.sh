#!/bin/sh
# measure.sh -- card FQ-79 (NULL-MEMBER-COPY-TEST-PATH). The slice route
# (`fluent-bit-tail-pause`, crates/quirin-audit-plugin-measure/inputs/live.json),
# the route the follow-up was measured on, run once per side, one after the
# other, each under one `gate_slot.py audit` slot (never two at once), with the
# environment and argv the measure plugin gives a configured-selection route
# (sides.rs): QCORE_CLANG, QCORE_NULL_PROPERTY, QCORE_CROSS_UNIT_LINK_MAP,
# `current --memory-budget-mib 7168 ...`.
#
#   sh measure.sh NAME TREE
#
# TREE is a source tree of the side's revision (base: a detached worktree of
# the card's parent commit; tip: the card worktree). It builds its release
# quirin-audit and runs `providers/package.py checkers`, then the route; the
# output lands in private/fq79/NAME/.
set -u
W=$(cd "$(dirname "$0")/../../../.." && pwd)
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
INPUTS=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
D=$W/private/fq79
NAME=$1
T=$(cd "$2" && pwd)
OUT=$D/$NAME
mkdir -p "$OUT"
(cd "$T" && python3 "$W/scripts/gate_slot.py" build -- \
  sh "$ENV" cargo build --release -p qcore-audit) > "$OUT/build.log" 2>&1 || exit 3
(cd "$T" && python3 "$W/scripts/gate_slot.py" build -- \
  sh "$ENV" python3 providers/package.py checkers --audit-bin "$T/target/release/quirin-audit") \
  > "$OUT/checkers.log" 2>&1 || exit 4
sha256sum "$T/target/release/quirin-audit" > "$OUT/binary.sha256"
git -C "$T" rev-parse HEAD > "$OUT/revision.txt"
P=$INPUTS/private/w47-tail/attempt-1/prep
cd "$T" || exit 2
QCORE_CLANG=/usr/lib/llvm-21/bin/clang \
QCORE_NULL_PROPERTY=$OUT/slice-null.jsonl \
QCORE_OUTER_PROJECTION=$OUT/slice-outer.json \
QCORE_CROSS_UNIT_LINK_MAP=$T/docs/reports/w48-bu-single-leaf-bodies/link-map.corpus.json \
  python3 "$W/scripts/gate_slot.py" audit --memory-budget 7G --receipt "$OUT/slice.slot.json" -- \
  sh "$ENV" "$T/target/release/quirin-audit" current --memory-budget-mib 7168 \
  --checkout "$P/fluent-bit-clang-source" \
  --profile-directory "$T/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --selection "$T/contract/profiles/fluent-bit/tail-pause-selection.json" \
  --jobs 4 --report "$OUT/resource-diagnostics.json" \
  > "$OUT/console.log" 2> "$OUT/stderr.log"
echo $? > "$OUT/exit"
