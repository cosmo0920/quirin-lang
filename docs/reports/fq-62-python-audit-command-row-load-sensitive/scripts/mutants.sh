#!/bin/sh
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.
# usage: mutants.sh <worktree> <scratch> : run the FQ-62 row against three runner mutants
W=$1; S=$2
run() {
  rm -rf "$S/m"; mkdir -p "$S/m/scripts/tests"
  cp "$W/scripts/check_lean_audits.py" "$S/m/scripts/"; cp "$W/scripts/tests/test_check_lean_audits.py" "$S/m/scripts/tests/"
  python3 - "$S/m/scripts/check_lean_audits.py" "$2" "$3" <<'P'
import sys; p, old, new = sys.argv[1:]; s = open(p).read(); assert old in s, old; open(p, "w").write(s.replace(old, new, 1))
P
  (cd "$S/m/scripts/tests" && python3 -m unittest test_check_lean_audits.ParallelAuditTests.test_every_audit_runs_once_with_the_sequential_command >/dev/null 2>"$S/$1.err"); echo "$1 exit $? :: $(grep -m1 -E 'AssertionError' "$S/$1.err")"
}
run control 'def audit_command(name):' 'def audit_command(name):'
run sequential 'if jobs > 1:' 'if False:'
run duplicate 'futures.append(pool.submit(one, index, audit))' 'futures.append(pool.submit(one, index, audit)); pool.submit(one, index, audit) if index == 2 else None'
run no-shutdown 'pool.shutdown(wait=True, cancel_futures=True)' 'pass'
