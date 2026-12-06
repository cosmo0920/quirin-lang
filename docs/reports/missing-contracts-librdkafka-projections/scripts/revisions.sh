#!/bin/sh
# revisions.sh -- SHA-256 of the three librdkafka 2.15.0 files that define or
# declare the six candidates, at the prepared 1a9b0d532 checkout and at the
# live routes' revisions 66910c10, 046accf6 and 6d12f29c.
Q=/home/cosmo/Documents/GitHub/quirin-lang/private
for t in \
  "1a9b0d532 $Q/fb-1a9b0d532/fluent-bit-clang-source" \
  "66910c10 $Q/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source" \
  "046accf6 $Q/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source" \
  "6d12f29c $Q/live-inputs/private/w47-tail/attempt-1/prep/fluent-bit-clang-source"; do
  set -- $t
  for f in rd.h rdkafka_queue.h rdkafka_queue.c; do
    h=$(sha256sum "$2/lib/librdkafka-2.15.0/src/$f" | cut -c1-16)
    echo "$1 $f $h"
  done
done
