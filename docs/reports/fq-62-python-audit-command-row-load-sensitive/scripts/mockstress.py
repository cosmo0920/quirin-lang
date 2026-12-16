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
import sys, threading
from unittest.mock import MagicMock
sys.setswitchinterval(1e-6)
bad = 0
for trial in range(300):
    m = MagicMock(return_value=0.0)
    barrier = threading.Barrier(8)
    def w(k):
        barrier.wait()
        for i in range(500): m(("cmd", k, i), cwd="p", quiet=True)
    ts = [threading.Thread(target=w, args=(k,)) for k in range(8)]
    [t.start() for t in ts]; [t.join() for t in ts]
    got = sorted(c.args[0] for c in m.call_args_list)
    want = sorted(("cmd", k, i) for k in range(8) for i in range(500))
    if got != want or m.call_count != 4000 or len(m.mock_calls) != 4000: bad += 1
print(f"python={sys.version.split()[0]} trials=300 calls/trial=4000 threads=8 corrupted_trials={bad}")
