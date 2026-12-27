#!/bin/sh
# The opt-in current route over the seventeen production units that write a
# declared counter or cell member (fb_writes.py), base and tip, each from its
# own `git archive`.
#   sh unit-route.sh WORKTREE REV NAME      writes WORKTREE/private/route-NAME
W=$(cd "$1" && pwd); REV=$2; N=$3
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
T=$W/private/side-$N; O=$W/private/route-$N
mkdir -p "$T" "$O"
git -C "$W" archive "$REV" | tar -xm -C "$T" || exit 2
cd "$T" || exit 2
export CARGO_TARGET_DIR="$W/private/target-side" CARGO_BUILD_JOBS=2
[ -x "$O/quirin-audit" ] || {
python3 "$W/scripts/gate_slot.py" build -- sh "$ENV" sh -c \
  'cargo build --release --locked -p qcore-audit --bin quirin-audit && python3 providers/package.py checkers' > "$O/build.log" 2>&1 || exit 3
cp "$CARGO_TARGET_DIR/release/quirin-audit" "$O/quirin-audit"; }
printf '{"schema_version":1,"name":"declared-member-write","description":"measurement only","groups":[{"library":"fluent_bit","label":"fluent-bit","files":["src/flb_task.c","src/flb_engine.c","src/flb_engine_dispatch.c","src/flb_input.c","src/flb_input_chunk.c","src/flb_input_ingest.c","src/flb_input_thread.c","src/flb_output.c","src/flb_output_thread.c","src/flb_scheduler.c","src/flb_downstream.c","src/flb_upstream.c","src/flb_io.c","src/flb_network.c","src/flb_sqldb.c","src/http_server/flb_hs.c","src/http_server/api/v1/health.c"]}]}\n' > "$O/selection.json"
python3 docs/reports/archive/contracts-and-premises/openssl-provider-plugin/evidence/opt_in_providers.py "$T" > "$O/providers.args" || exit 4
python3 docs/reports/audit-wall-time-measure/scripts/drop_sync_modules.py "$O/providers.args" || exit 4
set --
while IFS= read -r l; do set -- "$@" "$l"; done < "$O/providers.args"
export SOURCE_DATE_EPOCH=1767225600
export QCORE_LIBRARY_VERSION_COMPILE_DATABASE="$P/fluent-bit-clang-production/compile_commands.json"
python3 "$W/scripts/gate_slot.py" audit --memory-budget 7G --stall-timeout 1h -- \
 sh "$ENV" "$O/quirin-audit" current \
  --checkout "$P/fluent-bit-clang-source" --profile-directory "$T/contract/profiles/fluent-bit" \
  --compile-database "$P/fluent-bit-clang-production/compile_commands.json" \
  --monkey-database "$P/monkey/monkey-build/compile_commands.json" --monkey-linked \
  --monkey-source-report "$O/monkey-source.json" \
  --selection "$O/selection.json" --load-path "$T/providers/user-crates-load-path.json" \
  "$@" --report "$O/resource-diagnostics.json" --jobs 2 > "$O/run.log" 2>&1
rc=$?; echo "$rc" > "$O/exit"; exit "$rc"
