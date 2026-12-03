#!/bin/sh
# compare.sh MANIFEST BASE TIP OUTSTEM -- the harness comparison into OUTSTEM-result.json and OUTSTEM.md
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
cd "$W" || exit 2
python3 scripts/call_boundary_acceptance.py --manifest "$1" --base "$2" --tip "$3" \
  --markdown "$4.md" > "$4-result.json"
echo "compare exit $?"
python3 -c "
import json,sys;r=json.load(open(sys.argv[1]))
print(r.get('invalid_controls'),r.get('positives'),r.get('abstentions'),dict(r.get('transitions',{})))" "$4-result.json"
