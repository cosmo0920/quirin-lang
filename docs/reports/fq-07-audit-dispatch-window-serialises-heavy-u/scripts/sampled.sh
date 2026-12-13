#!/bin/sh
# Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: opt-in-current.sh with the
# spool sampler beside it (started and stopped here, by its captured PID).
#   sh sampled.sh SIDE OUT PREPARED JOBS [BIN]
S=$(cd "$(dirname "$0")" && pwd)
SIDE=$1
OUT=$2
rm -f "$OUT/sampler.stop"
python3 "$S/spool_sampler.py" "$SIDE/private/audit-retained-products" "$OUT/spools.json" "$OUT/sampler.stop" &
SAMPLER=$!
sh "$S/opt-in-current.sh" "$SIDE" "$OUT" "${5:-$SIDE/target/release/quirin-audit}" "$3" "$4"
STATUS=$?
touch "$OUT/sampler.stop"
wait "$SAMPLER"
exit $STATUS
