#!/bin/sh
# Reruns FQ-30's census (rule 11ra) over the two `current` reports it read.
# Inputs are read-only: the main checkout's Fluent Bit 046accf6 preparation and
# the reports named below (digests in the card report).
set -e
HERE=$(dirname "$0")
M=/home/cosmo/Documents/GitHub/quirin-lang/private
DB="$M/fb-046accf6/fluent-bit-clang-production/compile_commands.json $M/fb-046accf6/monkey/monkey-build/compile_commands.json"
# Main at 2c60986b0 (an ancestor of the card base 7990ad584).
python3 "$HERE/census.py" "$M/measure-main-2c60986b0/run/resource-diagnostics.json" \
  current "$HERE/current-2c60986b0.json" $DB
# The most recent full `current` report on the host (card branch r12h, abf592a93).
python3 "$HERE/census.py" /home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/r12h/private/r12h/run-tip/resource-diagnostics.json \
  current-r12h "$HERE/current-r12h-abf592a93.json" $DB
