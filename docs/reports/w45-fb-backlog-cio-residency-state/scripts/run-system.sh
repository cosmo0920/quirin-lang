#!/bin/sh
# run-system.sh NAME TREE -- W45-FB-BACKLOG-CIO-RESIDENCY-STATE probe: TREE is
# a `git archive` of the measured revision (libevent cloned in at its pinned
# revision). Build its own release quirin-audit, then run the
# fluent-bit-system route over private/fb-046accf6 into
# private/m/run-NAME/system, admitted through scripts/gate_slot.py's audit
# class. Adapted from W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH's run.sh; the
# opt-in route is not run, because the card stopped before a semantic change.
W=$(cd "$(dirname "$0")/../../../.." && pwd)
N=$1
T=$(cd "$2" && pwd)
O=$W/private/m/run-$N
S=$W/docs/reports/w45-fb-backlog-cio-residency-state/scripts
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
mkdir -p "$O"
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
python3 "$W/scripts/gate_slot.py" audit -- sh "$S/system.sh" "$T" "$O/system" > "$O/system-slot.log" 2>&1
echo done > "$O/finished"
