#!/bin/sh
# record.sh BIN NAME -- record the fixtures with BIN into private/probe/fixtures-NAME.json
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
cd "$W" || exit 2
mkdir -p private/probe
rm -rf "private/probe/work-$2"
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 scripts/call_boundary_acceptance.py record \
  --quirin-audit "$1" --manifest contract/acceptance/call-boundary/manifest.json \
  --work "private/probe/work-$2" --out "private/probe/fixtures-$2.json" > "private/probe/record-$2.log" 2>&1
echo "record exit $?"
tail -3 "private/probe/record-$2.log"
