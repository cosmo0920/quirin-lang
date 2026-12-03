#!/bin/sh
# LIVE-ROUTES-REBASELINE step 3: one measurement of every live route over the
# re-pinned inputs. The measure plugin needs two sides; the second is spent on
# the old chain's end so the run separates the two effects:
#   end  = rev:556460e31 (the last published baseline, old chain) on the new
#          inputs -> against its committed baseline: the input/host effect;
#   main = rev:28c7684c6 (this card's base) -> against `end`: the analyzer
#          effect of the 118 unpublished landings.
# The routes take their own audit slots through scripts/gate_slot.py.
# usage: smoke.sh WORKTREE OUTPUT
set -u
w="$1"; out="$2"
base=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
cd "$w" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh \
  "$w/target/release/quirin-audit" --plugin-path "$w/target/release" \
  --output "$out" --timeout-ms 36000000 measure \
  --inputs "$w/crates/quirin-audit-plugin-measure/inputs/live.json" \
  --inputs-base "$base" --repository "$w" \
  --side end=rev:556460e31f4b0fe00cfa477855771ed50f209236 \
  --side main=rev:28c7684c6
