#!/bin/sh
# rerun-opt-in.sh NAME -- rerun only the opt-in current route for the side
# tree run.sh built (private/m/side-NAME) into private/m/run-NAME/opt-in-2.
# The base's first opt-in attempt (run-base/opt-in) named the pre-archive
# path of opt_in_providers.py, selected no provider and was refused (exit 1,
# "a contract load path is given but no provider is selected"); it is kept
# and discarded as evidence.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-afce2488b42208d14
S=$W/docs/reports/rust-side-contract-migration/scripts
T=$W/private/m/side-$1
sh "$S/opt-in-current.sh" "$T" "$W/private/m/run-$1/opt-in-2" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
