#!/bin/sh
# probe.sh BINARY PROBE_FILE OUT -- run the test binary's zz_probe over one
# unit per line (generic d_*/k_* contracts); every row's status, keys, premises.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a8a0d5dd5eb141120
cd "$W/crates/qcore-c-gateway" || exit 2
K2R_PROBE_FILE="$2" sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh \
  "$1" zz_probe --nocapture > "$3" 2>&1
echo "exit $?"
grep -E '^PROBE|^   |panicked' "$3"
