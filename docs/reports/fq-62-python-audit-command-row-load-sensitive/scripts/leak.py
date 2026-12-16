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
import sys, unittest, threading, io, contextlib
sys.path.insert(0, sys.argv[1])
import test_check_lean_audits as t
leaks = {}
for rep in range(int(sys.argv[2])):
    for name in unittest.TestLoader().getTestCaseNames(t.ParallelAuditTests):
        r = unittest.TestResult()
        with contextlib.redirect_stdout(io.StringIO()):
            t.ParallelAuditTests(name).run(r)
        alive = [th.name for th in threading.enumerate() if th is not threading.main_thread()]
        if alive or r.failures or r.errors:
            leaks.setdefault(name, []).append((alive, len(r.failures + r.errors)))
print("reps", sys.argv[2], "leaks/fails:", {k: len(v) for k, v in leaks.items()}, [v[:2] for v in leaks.values()])
