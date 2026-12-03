#!/bin/sh
# LIVE-ROUTES-REBASELINE step 3: one measurement of every live route over the
# re-pinned inputs. The measure plugin needs two sides; the second is spent on
# the old chain's end so the run separates the two effects:
#   end  = 556460e31 (the last published baseline, old chain) on the new
#          inputs -> against its committed baseline: the input/host effect;
#   main = this card's checkout (analyzer identical to its base 28c7684c6;
#          the card changes no Rust) -> against `end`: the analyzer effect of
#          the landings since.
# This host refuses unprivileged user namespaces
# (kernel.apparmor_restrict_unprivileged_userns=1), so `rev:` sides, which run
# in a private mount namespace, cannot run: both sides are directory sides,
# `end` a `git archive` of 556460e31 with the libevent submodule (the same
# d82464a2 both revisions pin) copied in, built in place.
# The routes take their own audit slots through scripts/gate_slot.py.
# usage: smoke.sh WORKTREE OUTPUT
set -u
w="$1"; out="$2"
base=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
end="$w/private/side-556460e31"
cd "$w" || exit 2
if [ ! -d "$end" ]; then
  mkdir -p "$end" || exit 2
  git archive 556460e31f4b0fe00cfa477855771ed50f209236 | tar -x -C "$end" || exit 3
  rmdir "$end/third_party/libevent" 2>/dev/null
  mkdir -p "$end/third_party/libevent" || exit 2
  git -C third_party/libevent archive d82464a277d0f42703702c4dfd9af6af38595a83 \
    | tar -x -C "$end/third_party/libevent" || exit 3
fi
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh \
  "$w/target/release/quirin-audit" --plugin-path "$w/target/release" \
  --output "$out" --timeout-ms 36000000 measure \
  --inputs "$w/crates/quirin-audit-plugin-measure/inputs/live.json" \
  --inputs-base "$base" --repository "$w" \
  --side "end=$end" --side "main=$w"
