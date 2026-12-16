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
"""Repeat one test many times; optional tiny switch interval to force interleaving."""
import sys, unittest, time
sys.path.insert(0, sys.argv[1])
import test_check_lean_audits as t
n = int(sys.argv[2]); sw = float(sys.argv[3]) if len(sys.argv) > 3 else None
if sw: sys.setswitchinterval(sw)
name = sys.argv[4] if len(sys.argv) > 4 else "test_every_audit_runs_once_with_the_sequential_command"
fails = 0; examples = []
start = time.monotonic()
for i in range(n):
    r = unittest.TestResult()
    t.ParallelAuditTests(name).run(r)
    bad = r.failures + r.errors
    if bad:
        fails += 1
        if len(examples) < 3: examples.append(bad[0][1][-1500:])
print(f"runs={n} fails={fails} switch={sw} secs={time.monotonic()-start:.1f}")
for e in examples: print(e)
