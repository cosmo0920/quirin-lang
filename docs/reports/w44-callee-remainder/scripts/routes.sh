#!/bin/sh
# routes.sh NAME -- W44-CALLEE-REMAINDER: W44's run.sh, second half, over the
# side tree build.sh built: the opt-in current route into private/m/run-NAME
# and the fluent-bit-system route into private/m/sys-NAME.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a041c13d1959b9b4f
S=$W/docs/reports/w44-callee-remainder/scripts
N=$1
T=$W/private/m/side-$N
sh "$S/opt-in-current.sh" "$T" "$W/private/m/run-$N" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
sh "$S/system.sh" "$T" "$W/private/m/sys-$N"
