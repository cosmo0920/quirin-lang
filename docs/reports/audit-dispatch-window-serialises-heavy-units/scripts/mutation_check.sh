#!/bin/sh
# Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: show that the heavy-first
# test fails under the old window (lane disabled), then restore the file by
# rewriting its bytes and run the parallel tests green.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-afa88caba8c9e9014
F=$W/crates/qcore-audit/src/parallel/dispatch_window.rs
O=$W/private/dw/mutation
mkdir -p "$O"
cd "$W" || exit 2
python3 -c "
import sys
p, o = sys.argv[1], sys.argv[2]
b = open(p, 'rb').read()
open(o + '/original.rs', 'wb').write(b)
old = b'|| unconsumed < self.jobs'
assert b.count(old) == 1
open(p, 'wb').write(b.replace(old, b'|| false && unconsumed < self.jobs'))
" "$F" "$O"
sh private/dw/envrun.sh cargo test -p qcore-audit --lib parallel::tests::a_heavy_task_beyond_the_window > "$O/mutated.log" 2>&1
echo $? > "$O/mutated.exit"
python3 -c "
import sys
p, o = sys.argv[1], sys.argv[2]
b = open(o + '/original.rs', 'rb').read()
open(p, 'wb').write(b)
assert open(p, 'rb').read() == b
" "$F" "$O"
touch "$F"
sh private/dw/envrun.sh cargo test -p qcore-audit --lib parallel > "$O/restored.log" 2>&1
echo $? > "$O/restored.exit"
