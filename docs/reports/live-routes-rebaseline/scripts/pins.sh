#!/bin/sh
# LIVE-ROUTES-REBASELINE: the SHA-256 of every pinned untracked input under the
# shared inputs base, its compile-database entry count, and a check that no
# generated LuaJIT VM source (lj_vm.S) exists in any prepared build tree (the
# frozen inputs had none).
# usage: pins.sh [INPUTS_BASE]
set -u
base="${1:-/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs}"
cd "$base" || exit 2
for f in \
  build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source/build/compile_commands.json \
  build/cycle19/c-gateway-wave-pin/monkey/monkey-build/compile_commands.json \
  private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-production/compile_commands.json \
  private/w45-fb/w46-external-callee-contracts/attempt-1/prepare.json \
  private/w47-tail/attempt-1/prep/fluent-bit-clang-production/compile_commands.json \
  private/w47-tail/attempt-1/prep/prepare.json; do
  sum=$(sha256sum "$f" | cut -d' ' -f1)
  case "$f" in *compile_commands.json) n=$(grep -c '"file"' "$f");; *) n=-;; esac
  echo "$sum $n $f"
done
echo "packages: $(ls build/cycle19/provider-packages-wave20 | tr '\n' ' ')"
echo "lj_vm.S files: $(find build/cycle19/c-gateway-wave-pin private/w45-fb private/w47-tail -name lj_vm.S | wc -l)"
