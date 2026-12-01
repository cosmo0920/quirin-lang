#!/bin/sh
# fetch.sh OUT PATH... -- W44-CALLEE-REMAINDER: fetch each Fluent Bit PATH at
# 66910c10 from the public upstream repository into OUT/PATH (no checkout of
# that revision exists on this host); bodies.py then compares definitions.
OUT=$1; shift
BASE=https://raw.githubusercontent.com/fluent/fluent-bit/66910c10a4d7eafa810b84229cf2dcf7b0f26f97
for p in "$@"; do
  mkdir -p "$OUT/$(dirname "$p")"
  curl -sfL -A generic-client -o "$OUT/$p" "$BASE/$p"
  echo "$p $?"
done
