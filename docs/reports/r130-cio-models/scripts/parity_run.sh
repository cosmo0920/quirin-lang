#!/bin/sh
# Card R130-CIO-MODELS parity run: the standard `current` route over the
# selection's units, on a database restricted to those units (as r128 did).
# Usage: run.sh TAG BINARY
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a45b2dbaef0416398
FB=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
tag=$1
bin=$2
out=$W/private/cio/parity/$tag
mkdir -p "$out"
python3 - "$FB" "$out/compile_commands.json" <<'EOF'
import json, sys
fb, dest = sys.argv[1], sys.argv[2]
keep = ("src/flb_input_chunk.c", "lib/chunkio/src/cio_chunk.c", "lib/chunkio/src/cio_scan.c")
db = json.load(open(f"{fb}/fluent-bit-clang-production/compile_commands.json"))
rows = [e for e in db if any(e["file"].endswith("/fluent-bit-clang-source/" + k) for k in keep)]
json.dump(rows, open(dest, "w"), indent=1)
print(len(rows), "entries")
EOF
cd "$W" || exit 2
sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh python3 scripts/gate_slot.py audit -- \
  "$bin" current \
  --checkout "$FB/fluent-bit-clang-source" \
  --profile-directory contract/profiles/fluent-bit \
  --compile-database "$out/compile_commands.json" \
  --selection "$W/private/cio/parity/selection.json" \
  --report "$out/report.json" \
  --jobs 3 > "$out/run.log" 2>&1
echo $? > "$out/run.exit"
