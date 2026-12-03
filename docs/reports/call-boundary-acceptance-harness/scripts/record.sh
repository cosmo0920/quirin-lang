#!/bin/sh
# record.sh BIN WORK OUT -- record the fixture report with BIN.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a635b846389c58571
cd "$W" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 scripts/call_boundary_acceptance.py record \
  --quirin-audit "$1" --manifest contract/acceptance/call-boundary/manifest.json --work "$2" --out "$3"
echo $? > "$2.exit"
