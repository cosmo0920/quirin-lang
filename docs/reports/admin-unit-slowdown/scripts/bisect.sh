#!/bin/sh
# bisect.sh REV... : side tree "bis" at each REV with timers, one probe stopped at a second unit pass
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a2b3dd7292a12d929
M=$W/private/aus; S=$M/bis; ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
for R in "$@"; do
 mkdir -p "$S"; find "$S" -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} +
 git -C "$W" archive "$R" | tar -xm -C "$S"; python3 "$M/scripts/timers.py" "$S" || { echo "$R timers failed"; continue; }
 (cd "$S" && python3 "$W/scripts/gate_slot.py" build --receipt "$M/build-$R.json" -- sh "$ENV" sh -c 'cargo build --release --locked -p qcore-audit --bin quirin-audit && python3 providers/package.py checkers') > "$M/build-$R.log" 2>&1 || { echo "$R build failed"; continue; }
 cp "$S/target/release/quirin-audit" "$M/bin/quirin-audit-bis-$R"
 AUS_STOP=1 sh "$M/scripts/probe.sh" "bis-$R" "bis-$R" bis rdkafka_admin.c > /dev/null
 echo "$R $(python3 "$M/scripts/sum.py" "$M/run-bis-$R/timers.tsv") load $(cat $M/run-bis-$R/load.before | cut -d' ' -f1-3) -> $(cut -d' ' -f1-3 $M/run-bis-$R/load.after)" | tee -a "$M/bisect.log"
done
