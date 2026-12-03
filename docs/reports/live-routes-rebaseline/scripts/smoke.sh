#!/bin/sh
# LIVE-ROUTES-REBASELINE step 3: one measurement of every live route over the
# re-pinned inputs. The measure plugin needs two sides; the second is spent on
# the old chain's end so the run separates the two effects:
#   end  = 556460e31 (the last published baseline, old chain) on the new
#          inputs -> against its committed baseline: the input/host effect;
#   main = 28c7684c6 (this card's base) -> against `end`: the analyzer effect
#          of the landings since; its figures are the new chain's baselines.
# This host refuses unprivileged user namespaces
# (kernel.apparmor_restrict_unprivileged_userns=1), so `rev:` sides, which run
# in a private mount namespace, cannot run. Both sides are directory sides: a
# `git archive` of the revision with third_party/libevent a git clone at the
# pinned d82464a2 (the route checks the submodule's revision with git), built
# in place. Neither is the live worktree, which a route reads from start to
# end (an in-place side refuses when its tree changes during the run).
# The routes take their own audit slots through scripts/gate_slot.py.
# usage: smoke.sh WORKTREE OUTPUT
set -u
w="$1"; out="$2"
base=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
cd "$w" || exit 2
side() { # name revision
  dir="$w/private/side-$1"
  if [ ! -d "$dir" ]; then
    mkdir -p "$dir" || exit 2
    git archive "$2" | tar -x -C "$dir" || exit 3
    rm -rf "$dir/third_party/libevent"
    git clone -q --no-checkout "$w/third_party/libevent" "$dir/third_party/libevent" || exit 3
    git -C "$dir/third_party/libevent" checkout -q --detach d82464a277d0f42703702c4dfd9af6af38595a83 || exit 3
  fi
}
side 556460e31 556460e31f4b0fe00cfa477855771ed50f209236
side 28c7684c6 28c7684c6
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh \
  "$w/target/release/quirin-audit" --plugin-path "$w/target/release" \
  --output "$out" --timeout-ms 36000000 measure \
  --inputs "$w/crates/quirin-audit-plugin-measure/inputs/live.json" \
  --inputs-base "$base" --repository "$w" \
  --side "end=$w/private/side-556460e31" --side "main=$w/private/side-28c7684c6"
