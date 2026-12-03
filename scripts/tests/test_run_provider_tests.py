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

"""Unit tests for scripts/run_provider_tests.py."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import run_provider_tests as mod  # noqa: E402


class ProviderShardTests(unittest.TestCase):
    def test_parse_shard_accepts_valid_and_rejects_invalid(self):
        self.assertEqual(mod.parse_shard("1/3"), (1, 3))
        self.assertEqual(mod.parse_shard("3/3"), (3, 3))
        for bad in ("0/3", "4/3", "1/0", "1", "a/b", "1/2/3"):
            with self.assertRaises(Exception):
                mod.parse_shard(bad)

    def test_discover_and_shard_targets_form_exact_disjoint_cover(self):
        meta = {
            "workspace_members": ["conformance#0.1.0", "quirin-provider-libc#0.1.0"],
            "packages": [
                {
                    "id": "conformance#0.1.0",
                    "name": "conformance",
                    "targets": [
                        {"kind": ["lib"], "name": "conformance", "test": True, "doctest": True},
                        {"kind": ["test"], "name": "packages", "test": True},
                        {"kind": ["test"], "name": "source_effect", "test": True},
                        {"kind": ["test"], "name": "teardown_capability", "test": True},
                        {"kind": ["test"], "name": "call_use_capability", "test": True},
                        {"kind": ["test"], "name": "counter_effect", "test": True},
                        {"kind": ["test"], "name": "cmetrics_unit", "test": True},
                    ],
                },
                {
                    "id": "quirin-provider-libc#0.1.0",
                    "name": "quirin-provider-libc",
                    "targets": [
                        {"kind": ["lib"], "name": "quirin_provider_libc", "test": True, "doctest": False},
                    ],
                },
            ],
        }
        targets = mod.discover_targets(meta)
        shards = [mod.shard_targets(targets, idx, 3) for idx in range(1, 4)]
        seen = [t.uid for shard in shards for t in shard]
        self.assertEqual(sorted(seen), sorted(t.uid for t in targets))
        self.assertEqual(len(seen), len(set(seen)))
        # All 6 heavy conformance integration tests are spread 2 per shard.
        heavy_counts = [sum(1 for t in shard if t.heavy) for shard in shards]
        self.assertEqual(heavy_counts, [2, 2, 2])


if __name__ == "__main__":
    unittest.main()
