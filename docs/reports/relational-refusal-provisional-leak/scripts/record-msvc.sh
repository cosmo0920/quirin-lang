#!/bin/sh
# record-msvc.sh BIN NAME -- record the fixtures with Clang targeting x86_64-pc-windows-msvc.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
cd "$W" || exit 2
rm -rf "private/probe/work-$2"
PATH="/usr/lib/llvm-21/bin:$PATH" QCORE_CLANG=$W/private/m/scripts/clang-msvc.sh \
  python3 scripts/call_boundary_acceptance.py record --quirin-audit "$1" \
  --manifest contract/acceptance/call-boundary/manifest.json --work "private/probe/work-$2" \
  --out "private/probe/fixtures-$2.json" > "private/probe/record-$2.log" 2>&1
echo "record exit $?"
python3 -c "
import json,sys
a=json.load(open(sys.argv[1]));b=json.load(open(sys.argv[2]))
print('units equal to LP64:', a['units']==b['units'])" "private/probe/fixtures-$2.json" private/probe/fixtures-rel-tip.json
