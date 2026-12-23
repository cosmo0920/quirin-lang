#!/bin/sh
# build_tip.sh REV: side tree `tip` of REV, the audit binary and the checking one.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af74dc1e2fe9f370a
M=$W/private/ucbr; REV=$1; S=$M/tip
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
mkdir -p "$S"
find "$S" -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} +
[ -d "$S/target" ] || cp -a "$M/base/target" "$S/target"
git -C "$W" archive "$REV" | tar -xm -C "$S" || exit 2
echo "$REV" > "$S/SIDE_REV"; cd "$S" || exit 2
export QCORE_AUDIT_BUILD_COMMIT=61766de60c957e2550ce47dae9f7de22f498b02b
python3 "$W/scripts/gate_slot.py" build --receipt "$M/build-tip.json" -- sh "$ENV" sh -c "
 export CARGO_PROFILE_RELEASE_DEBUG=line-tables-only
 cargo build --release --locked -p qcore-audit --bin quirin-audit --features qcore-c-gateway/cfg-reuse-check && cp target/release/quirin-audit $M/bin/quirin-audit-check &&
 cargo build --release --locked -p qcore-audit --bin quirin-audit && cp target/release/quirin-audit $M/bin/quirin-audit-tip && python3 providers/package.py checkers" > "$M/build-tip.log" 2>&1
echo "tip exit $?" >> "$M/build-tip.log"
