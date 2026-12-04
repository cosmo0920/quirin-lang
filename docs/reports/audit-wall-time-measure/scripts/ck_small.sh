#!/bin/sh
# Card AUDIT-WALL-TIME-MEASURE: checkpoint reuse, measured small. The full
# route could not be rerun three times on this shared host (its sync
# pre-pass alone exceeds the slot's stall deadline), so this measures what
# --checkpoint-dir/--resume reuses on sync_scale.py's 51-entry database with
# its one-unit selection: a fresh run, a checkpoint fill and its --resume
# rerun on unchanged inputs, one after another in one `audit` slot, each
# timed, and every report artifact compared.
#
#   sh ck_small.sh OUT
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-ab987350d1ef432fa
S=$W/docs/reports/audit-wall-time-measure/scripts
T=$W/private/aw/side-tip
P=$W/private/aw/prep-tip
D=$W/private/aw/scale/n50/compile_commands.json
SEL=$W/private/aw/scale/selection.json
O=$1
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
mkdir -p "$O"
set --
while IFS= read -r line; do set -- "$@" "$line"; done < "$W/private/aw/run-j16/providers.args"
export QCORE_AUDIT_PROGRESS=1 SOURCE_DATE_EPOCH=1767225600 QCORE_LIBRARY_VERSION_COMPILE_DATABASE="$D"
one() {
  name=$1; shift
  mkdir -p "$O/$name"
  sh "$ENV" python3 "$S/timed.py" "$O/$name/run" -- "$T/target/release/quirin-audit" current \
    --checkout "$P/fluent-bit-clang-source" --profile-directory "$T/contract/profiles/fluent-bit" \
    --compile-database "$D" --selection "$SEL" --load-path "$T/providers/user-crates-load-path.json" \
    "$@" --report "$O/$name/resource-diagnostics.json" --jobs 16
  echo $? > "$O/$name/exit"
}
one fresh "$@"
one fill "$@" --checkpoint-dir "$O/ckpt"
one resume "$@" --checkpoint-dir "$O/ckpt" --resume
