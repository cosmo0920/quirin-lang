#!/bin/sh
# measure.sh -- card FQ-26 (BARE-CONNECTIVE-NULL-LEAF-REFINEMENT), after
# FQ-16's measure.sh. The card changes gateway code (crates/qcore-c-gateway/
# src), so each revision gets its own release quirin-audit, built in its own
# `git archive` side tree under private/m/side-NAME; each binary runs the
# opt-in current route (opt-in-current.sh, copied unchanged) over the pinned
# Fluent Bit 046accf6 checkout ($P/fluent-bit-clang-source, a real git
# checkout), after that tree's own `providers/package.py checkers` step.
#
#   sh measure.sh BASE TIP
W=$(cd "$(dirname "$0")/../../../.." && pwd)
S=$W/docs/reports/fq-26-bare-connective-null-leaf-refinement/scripts
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
mkdir -p "$W/private/m"
BASE=$1; TIP=$2
side() {
  T=$W/private/m/side-$1
  mkdir -p "$T"
  git -C "$W" archive "$2" | tar -x -C "$T" || exit 2
  if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
    rmdir "$T/third_party/libevent" 2>/dev/null
    git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
    git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
  fi
  (cd "$T" && python3 "$W/scripts/gate_slot.py" build -- \
    sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit) \
    > "$W/private/m/build-$1.log" 2>&1 || exit 2
  sha256sum "$T/target/release/quirin-audit" > "$W/private/m/binary-$1.sha256"
}
side base "$BASE"
side tip "$TIP"
git -C "$W" diff --stat "$BASE" "$TIP" -- 'crates/*/src' compiler > "$W/private/m/src-diff.txt"
for N in base tip; do
  (python3 "$W/scripts/gate_slot.py" audit --receipt "$W/private/m/$N.receipt.json" -- \
    sh "$S/opt-in-current.sh" "$W/private/m/side-$N" "$W/private/m/run-$N" \
      "$W/private/m/side-$N/target/release/quirin-audit" "$P" \
    > "$W/private/m/$N.log" 2>&1
  echo $? > "$W/private/m/$N.done") &
done
wait
