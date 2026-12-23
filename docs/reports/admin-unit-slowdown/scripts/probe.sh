#!/bin/sh
# probe.sh NAME BIN_REV CONTRACT_SIDE UNIT [ARGS...]: one-unit opt-in current (NO_SYNC), full database.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a2b3dd7292a12d929
M=$W/private/aus; P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
A=$W/docs/reports/audit-wall-time-measure/scripts
N=$1; BIN=$M/bin/quirin-audit-$2; TREE=$M/$3; UNIT=$4; shift 4
O=$M/run-$N
[ -e "$O" ] && { echo "$O exists" >&2; exit 2; }
mkdir -p "$O"
printf '{"schema_version":1,"name":"admin-unit","description":"measurement only","groups":[{"library":"librdkafka","label":"librdkafka","files":[%s]}]}\n' "$(echo "$UNIT" | tr , '\n' | sed 's|.*|"lib/librdkafka-2.15.0/src/&"|' | paste -sd,)" > "$O/selection.json"
cd "$TREE" || exit 2
python3 docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py "$TREE" > "$O/providers.args" || exit 2
[ "${NO_SYNC:-1}" = 1 ] && { python3 "$A/drop_sync_modules.py" "$O/providers.args" || exit 2; }
while IFS= read -r l; do set -- "$@" "$l"; done < "$O/providers.args"
GDB=; [ "${PROFILE:-}" = 1 ] && { export GAPO_SAMPLES="$O/samples.jsonl" GAPO_INTERVAL=1; GDB="gdb -q -batch -nx -x $W/docs/reports/archive/language-and-tooling/deep-ast-transports-and-wall-time/scripts/gdb_sampler.py --args"; }
export AUS_TIMERS="$O/timers.tsv"
export SOURCE_DATE_EPOCH=1767225600 QCORE_AUDIT_PROGRESS=1
export QCORE_LIBRARY_VERSION_COMPILE_DATABASE="$P/fluent-bit-clang-production/compile_commands.json"
cat /proc/loadavg > "$O/load.before"
python3 "$W/scripts/gate_slot.py" audit --memory-budget 7G --stall-timeout 4h --receipt "$O/slot.json" -- \
 sh "$ENV" python3 "$A/timed.py" "$O/run" -- $GDB "$BIN" current \
  --checkout "$P/fluent-bit-clang-source" --profile-directory "$TREE/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --monkey-database "$P/monkey/monkey-build/compile_commands.json" --monkey-linked \
  --monkey-source-report "$O/monkey-source.json" \
  --selection "$O/selection.json" --load-path "$TREE/providers/user-crates-load-path.json" \
  "$@" --report "$O/resource-diagnostics.json" --jobs "${JOBS:-3}" > "$O/slot.log" 2>&1
rc=$?; cat /proc/loadavg > "$O/load.after"
echo "$N exit=$rc load $(cut -d' ' -f1-3 $O/load.before) -> $(cut -d' ' -f1-3 $O/load.after): $(grep -h 'units under the loaded.*: done' $O/run.stderr)" | tee -a "$M/probe.log"
