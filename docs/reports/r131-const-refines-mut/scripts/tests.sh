#!/bin/sh
# Card R131-CONST-REFINES-MUT: the tests that load chunkio/lock_state.qv,
# chunkio/resource_lifecycle.qv or the multi-module view relation (the set
# R130-CIO-MODELS listed and R130-CONST-REFINES-MUT ran on its base). Each
# step's exit goes to a file; nothing is piped.
# Usage: tests.sh TAG ROOT   (ROOT: the base export or the card worktree)
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-af261254595c17eaa
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
out=$W/private/ccm/tests-$1
mkdir -p "$out"
cd "$2" || exit 2
run() {
  name=$1; shift
  sh "$ENV" python3 "$W/scripts/gate_slot.py" build -- "$@" > "$out/$name.log" 2>&1
  echo $? > "$out/$name.exit"
}
run corpus cargo test --locked --offline -p qcore-compiler --test qcore_contract_corpus
run loader cargo test --locked --offline -p qcore-compiler --test contract_loader
run views cargo test --locked --offline -p qcore-contract --test contract_views
run source-analysis cargo test --locked --offline -p quirin-source-analysis --lib chunk_
run verification cargo test --locked --offline -p qcore-verification --test source_effect --test source_effect_obligations --test composition_bounds --test source_effect_helper_target --test source_effect_mutations
run conformance cargo test --manifest-path providers/Cargo.toml --locked --offline -p qcore-provider-conformance --test source_effect
run chunkio cargo test --manifest-path providers/Cargo.toml --locked --offline -p qcore-provider-chunkio
