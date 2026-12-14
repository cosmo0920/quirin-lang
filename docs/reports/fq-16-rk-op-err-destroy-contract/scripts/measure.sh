#!/bin/sh
# measure.sh -- card FQ-16 (RK-OP-ERR-DESTROY-CONTRACT), copied from FL-03.
# W44-CALLEE-REMAINDER's job.sh/build.sh/routes.sh reduced to the one route
# the card can move: the opt-in current route (the only route that loads
# quirin-provider-openssl, through providers/user-crates-load-path.json).
# The fluent-bit-system route loads no user crate, so it cannot move.
#
# Each revision is a `git archive` side tree under private/m/side-NAME; one
# release quirin-audit, built in the tip tree, runs both (the card changes no
# file under crates/*/src or compiler/, so the binary is the same source at
# both revisions; checked by `git diff --stat BASE TIP -- crates/*/src
# compiler`). opt-in-current.sh (copied) installs each tree's own checker
# packages and reads each tree's own user load path.
#
#   sh measure.sh BASE TIP
W=$(cd "$(dirname "$0")/../../../.." && pwd)
S=$W/docs/reports/fq-16-rk-op-err-destroy-contract/scripts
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
}
side base "$BASE"
side tip "$TIP"
git -C "$W" diff --stat "$BASE" "$TIP" -- 'crates/*/src' compiler > "$W/private/m/src-diff.txt"
(cd "$W/private/m/side-tip" && sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit) \
  > "$W/private/m/build.log" 2>&1 || exit 2
BIN=$W/private/m/side-tip/target/release/quirin-audit
sha256sum "$BIN" > "$W/private/m/binary.sha256"
for N in base tip; do
  (python3 "$W/scripts/gate_slot.py" audit --receipt "$W/private/m/$N.receipt.json" -- \
    sh "$S/opt-in-current.sh" "$W/private/m/side-$N" "$W/private/m/run-$N" "$BIN" "$P" \
    > "$W/private/m/$N.log" 2>&1
  echo $? > "$W/private/m/$N.done") &
done
wait
