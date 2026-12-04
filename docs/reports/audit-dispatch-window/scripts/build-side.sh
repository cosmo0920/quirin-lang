#!/bin/sh
# Card AUDIT-DISPATCH-WINDOW-SERIALISES-HEAVY-UNITS: build one side tree's
# release quirin-audit and the provider checkers (run inside a build slot).
#   sh build-side.sh SIDE_TREE
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
cd "$1" || exit 2
sh "$ENV" cargo build --release --locked -p quirin-audit --bin quirin-audit || exit $?
sh "$ENV" python3 providers/package.py checkers
