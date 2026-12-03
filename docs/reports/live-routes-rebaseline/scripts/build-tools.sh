#!/bin/sh
# LIVE-ROUTES-REBASELINE step 1: the two historical tool trees the frozen
# preparations were made with, exported from this repository's history (not
# the working tree) into the shared inputs base.
#
# * prepare-2b48530ce: `quirin-audit prepare` as the system (W46, 2026-09-27)
#   and slice (W47, 2026-09-28) preparations ran it, before card
#   CURRENT-RUN-DEFECTS (a03df3cf2, 2026-11-05) made it also build the
#   generated inputs (lj_vm.S, the LuaJIT headers, the flex/bison outputs,
#   backtrace.h). The frozen inputs lack them (MEMBER-PREPASS-ASSEMBLY-UNITS:
#   "the corpus, system and slice routes' lj_vm.S fails preprocessing"), so
#   the faithful tool is the last revision before that card. 2b48530ce's
#   prepare.rs differs from W46/W47's c7cfb3f31 only by the .qcore -> .qv
#   rename of the source-rules file and a test.
# * tree-3f37cd075: the wave-20 composed tree whose providers/package.py built
#   provider-packages-wave20 (docs/reports/archive/waves-20-39/wave20-corpus).
#
# usage: build-tools.sh REPOSITORY [INPUTS_BASE]
set -u
repo="$1"
base="${2:-/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs}"
env=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
tools="$base/tools"
mkdir -p "$tools" || exit 2
for rev in 2b48530ce 3f37cd075; do
  case $rev in 2b48530ce) dir="$tools/prepare-$rev";; *) dir="$tools/tree-$rev";; esac
  if [ ! -d "$dir" ]; then
    mkdir -p "$dir" || exit 2
    git -C "$repo" archive "$rev" | tar -x -C "$dir" || exit 3
  fi
done
cd "$tools/prepare-2b48530ce" || exit 2
CARGO_TARGET_DIR="$tools/prepare-2b48530ce/target" \
  sh "$env" cargo build --release -p qcore-audit > "$tools/prepare-2b48530ce.build.log" 2>&1
echo "prepare-2b48530ce build exit $?"
sha256sum "$tools/prepare-2b48530ce/target/release/quirin-audit"
