#!/bin/sh
# usage: probe.sh BIN ROUTE SHAPE LO HI -> bisect the deepest reading that survives a 2 MiB thread
BIN=$1; ROUTE=$2; SHAPE=$3; LO=$4; HI=$5
ok() { FQ55_SHAPE=$SHAPE FQ55_ROUTE=$ROUTE FQ55_ARMS=$1 QCORE_CLANG=/usr/lib/llvm-21/bin/clang timeout 600 $BIN measure_one_reading_on_a_worker_stack --ignored --nocapture >/dev/null 2>&1; }
ok $LO || { echo "$BIN $ROUTE $SHAPE: lo $LO fails"; exit 1; }
ok $HI && { echo "$BIN $ROUTE $SHAPE: hi $HI passes"; exit 0; }
while [ $((HI-LO)) -gt 1 ]; do M=$(((LO+HI)/2)); if ok $M; then LO=$M; else HI=$M; fi; done
echo "$(basename $BIN) $ROUTE $SHAPE: deepest passing $LO, first overflow $HI"
