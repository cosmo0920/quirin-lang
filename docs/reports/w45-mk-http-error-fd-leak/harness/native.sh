#!/bin/sh
# native.sh NAME [--asan] -- W45-MK-HTTP-ERROR-FD-LEAK native observation.
# Compiles the audited Monkey's objects (build_monkey.py) and the harness
# (build_harness.py) into private/native/NAME, each through gate_slot.py,
# then runs the harness three times in each mode (page = the audited arm;
# page-absent and no-page = controls), each run in a fresh work directory,
# recording stdout, stderr and the exit code per run. With --asan the build
# carries -fsanitize=address (LeakSanitizer on by default on Linux x86-64).
# The prepared tree private/fb-046accf6 is only read.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a4295ad8712de6cec
H=$W/docs/reports/w45-mk-http-error-fd-leak/harness
# DB defaults to the Fluent Bit production database, whose lib/monkey entries
# are the configuration the --monkey-linked audit analysed (the unit row's
# compile_configuration); MONKEY_DB overrides it (the standalone monkey-build).
DB=${MONKEY_DB:-/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6/fluent-bit-clang-production/compile_commands.json}
ENV=/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh
N=$1
FLAG=$2
O=$W/private/native/$N
mkdir -p "$O"
python3 "$W/scripts/gate_slot.py" build -- sh "$ENV" python3 "$H/build_monkey.py" "$DB" "$O/obj" $FLAG > "$O/build-objects.log" 2>&1
echo $? > "$O/build-objects.exit"
python3 "$W/scripts/gate_slot.py" build -- sh "$ENV" python3 "$H/build_harness.py" "$DB" "$O/obj" "$O/fd_harness" $FLAG > "$O/build-harness.log" 2>&1
echo $? > "$O/build-harness.exit"
[ "$(cat "$O/build-harness.exit")" = 0 ] || exit 1
sha256sum "$O/fd_harness" > "$O/fd_harness.sha256"
: > "$O/results.txt"
for mode in page page-absent no-page; do
  for i in 1 2 3; do
    d=$O/work-$mode-$i
    rm -rf "$d"; mkdir -p "$d"
    ASAN_OPTIONS=detect_leaks=1 "$O/fd_harness" "$mode" "$d" > "$d/stdout" 2> "$d/stderr"
    echo $? > "$d/exit"
    echo "run=$mode-$i exit=$(cat "$d/exit") $(cat "$d/stdout")" >> "$O/results.txt"
  done
done
cat "$O/results.txt"
