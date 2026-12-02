#!/bin/sh
# extract.sh FULL_REPORT MANIFEST OUT -- the manifest's rows of a full report.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a635b846389c58571
cd "$W" || exit 2
python3 scripts/call_boundary_acceptance.py extract --report "$1" --manifest "$2" --out "$3"
echo $?
