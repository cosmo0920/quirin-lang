#!/bin/sh
# suite-census.sh TREE OUT -- run the qcore-c-gateway test suite of TREE (the
# card worktree at the measured commit) with the `indirect-census` feature,
# appending one QCORE_FORGET_USE_CENSUS line per borrowed use of a
# forget-marked identity (per analysis run) to OUT/forget-use-census.jsonl.
# Card FORGET-MARK-BORROWED-USE (after FORGET-PUBLISHED-STALE-MARK's script).
TREE=$(cd "$1" && pwd)
mkdir -p "$2"
OUT=$(cd "$2" && pwd)
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
cd "$TREE" || exit 2
QCORE_FORGET_USE_CENSUS="$OUT/forget-use-census.jsonl"
export QCORE_FORGET_USE_CENSUS
rm -f "$QCORE_FORGET_USE_CENSUS"
date -u +%FT%TZ > "$OUT/started"
sh "$ENV" cargo test -p qcore-c-gateway --features indirect-census --no-fail-fast \
  > "$OUT/test.log" 2>&1
echo $? > "$OUT/exit"
date -u +%FT%TZ > "$OUT/finished"
