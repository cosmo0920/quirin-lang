#!/bin/bash
# Peak RSS and wall time of the append-region tests (card APPEND-REGION-MEMORY).
# usage: measure.sh <test-binary> <out-dir>
# Each run is one gate_slot.py audit job under /usr/bin/time -v, one after the
# other (never two at once): every test alone with --exact, then the whole
# module at --test-threads=4 (the census probe skipped).
set -u
B=$1; O=$2
mkdir -p "$O"
M=ledger_transition::tests::append_region::
run() {
    local label=$1; shift
    python3 scripts/gate_slot.py audit --receipt "$O/$label.receipt.json" -- \
        sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh \
        /usr/bin/time -v -o "$O/$label.time" "$B" "$@" > "$O/$label.log" 2>&1
    echo "exit $?" >> "$O/$label.log"
}
for t in $("$B" --list 2>/dev/null | sed -n "s/^${M}\(.*\): test$/\1/p" | grep -v '^probe_append_region_memory'); do
    run "alone-$t" "$M$t" --exact --test-threads=1
done
run "module-t4" "$M" --skip probe_append_region_memory --test-threads=4
