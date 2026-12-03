#!/bin/sh
# winsim.sh OUT -- the Windows simulation: Clang targeting x86_64-pc-windows-msvc
# and Model::HOST forced to Llp64 (uncommitted, reverted, round trip checked),
# over the gateway tests this card touches.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a0536454f44dc7daf
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
O=$1
mkdir -p "$O"
cd "$W" || exit 2
F=crates/qcore-c-gateway/tests/support/memory_model.rs
cp "$F" "$O/memory_model.rs.orig"
python3 - "$F" <<'EOF'
import sys
p = sys.argv[1]
s = open(p).read()
old = "pub const HOST: Self = if cfg!(windows) {"
assert s.count(old) == 1
open(p, "w").write(s.replace(old, "pub const HOST: Self = if true {"))
EOF
export QCORE_CLANG=$W/private/m/scripts/clang-msvc.sh
sh "$ENV" python3 scripts/gate_slot.py build -- sh "$ENV" cargo test -p qcore-c-gateway \
  --test relational_postconditions > "$O/test.log" 2>&1
echo $? > "$O/exit"
python3 - "$F" "$O/memory_model.rs.orig" <<'EOF'
import sys
data = open(sys.argv[2], "rb").read()
open(sys.argv[1], "wb").write(data)
assert open(sys.argv[1], "rb").read() == data
EOF
touch "$F"
git diff --quiet -- "$F" && echo "restored" > "$O/restored"
cat "$O/exit"; cat "$O/restored"; grep -E '^test result|FAILED|panicked' "$O/test.log" | head
