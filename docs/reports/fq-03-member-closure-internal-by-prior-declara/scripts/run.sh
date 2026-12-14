#!/bin/sh
# run.sh NAME TREE -- MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION (copied from
# MEMBER-CLOSURE-DEFINITION-IDENTITY, paths changed, the build admitted through
# gate_slot.py's build class): TREE is a `git archive` of the measured
# revision (libevent cloned in at its pinned revision). Build its own release
# quirin-audit, then run the fluent-bit-system route and the opt-in current
# route (--monkey-linked) over private/fb-046accf6 into
# private/m/run-NAME/{system,optin}, each admitted through gate_slot.py's
# audit class.
S=$(cd "$(dirname "$0")" && pwd)
W=${W:-$(cd "$S/../../../.." && pwd)}
N=$1
T=$(cd "$2" && pwd)
O=$W/private/m/run-$N
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
mkdir -p "$O"
if [ ! -e "$T/third_party/libevent/CMakeLists.txt" ]; then
  rmdir "$T/third_party/libevent" 2>/dev/null
  git clone -q "$W/third_party/libevent" "$T/third_party/libevent" || exit 2
  git -C "$T/third_party/libevent" checkout -q d82464a277d0f42703702c4dfd9af6af38595a83 || exit 2
fi
cd "$T" || exit 2
python3 "$W/scripts/gate_slot.py" build -- sh "$ENV" cargo build --release -p qcore-audit --bin quirin-audit > "$O/build.log" 2>&1
echo $? > "$O/build.exit"
sha256sum "$T/target/release/quirin-audit" > "$O/binary.sha256"
python3 "$W/scripts/gate_slot.py" audit -- sh "$S/system.sh" "$T" "$O/system" > "$O/system-slot.log" 2>&1
python3 "$W/scripts/gate_slot.py" audit -- sh "$S/opt-in-current.sh" "$T" "$O/optin" "$T/target/release/quirin-audit" /home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6 > "$O/optin-slot.log" 2>&1
echo done > "$O/finished"
