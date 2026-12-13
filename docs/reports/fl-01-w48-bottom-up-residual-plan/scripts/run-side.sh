#!/bin/sh
# usage: run-side.sh TREE OUTDIR SELECTION (TREE: the analyzer tree with target/release built)
cd "$1" || exit 2
exec sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 "$1/scripts/gate_slot.py" audit -- env QCORE_CLANG=/usr/lib/llvm-21/bin/clang QCORE_NULL_PROPERTY="$2/null.jsonl" "$1/target/release/quirin-audit" current --checkout /home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source --profile-directory "$1/contract/profiles/fluent-bit" --compile-database /home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source/build/compile_commands.json --selection "$3" --jobs 2 --report "$2/resource-diagnostics.json"
