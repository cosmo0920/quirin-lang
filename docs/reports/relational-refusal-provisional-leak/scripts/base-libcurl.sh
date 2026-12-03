#!/bin/sh
# base-libcurl.sh -- the libcurl_user_crate_versions test in the base archive tree.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
cd "$W/private/m/side-base" || exit 2
sh "$ENV" python3 "$W/scripts/gate_slot.py" build -- sh "$ENV" cargo test -p qcore-audit --test libcurl_user_crate_versions > "$W/private/libcurl-base.log" 2>&1
echo "exit $?"
grep -E '^test |test result' "$W/private/libcurl-base.log"
