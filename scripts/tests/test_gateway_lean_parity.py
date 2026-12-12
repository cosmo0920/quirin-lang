#!/usr/bin/env python3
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

"""Meta-test: every `topic: gateway` rule names a `QCore.*` module or is
explicitly listed in the frozen exemption table with its (P) reason.

Created by card GLP-1 (gateway Lean parity). Keep each rule ID on its own line
so parallel cards (GLP-1, GLP-2, GLP-3) and the integrator merge cleanly.
"""

from __future__ import annotations

import re
import sys
import unittest
from pathlib import Path

TESTS_DIR = Path(__file__).resolve().parent
SCRIPTS_DIR = TESTS_DIR.parent
REPO_ROOT = SCRIPTS_DIR.parent

if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from gen_rule_docs import parse_rule, rule_paths  # noqa: E402
from listed_files import listed_files  # noqa: E402

QCORE_MODULE_RE = re.compile(r"\bQCore\.[A-Za-z0-9_.]+\b")

# Frozen exemption list for `topic: gateway` rules that do not name a `QCore.*`
# module. One rule ID per line. Removing a rule's ID when it gains Lean parity
# is enforced by the stale-exemption check below.
#
# GLP-1 discharged rules 5, 5a, 5d, 5e, 5f, 6; keeps (P) rules 7, 9.
# GLP-2 and GLP-3 IDs stay listed here until their cards land and the integrator
# removes their (D) IDs and records final (P) reasons.
EXEMPT_GATEWAY_RULES: dict[str, str] = {
    "7": "(P) Pinned corpus leak-diagnostic count (34 across 185 units) and re-pin attribution taxonomy; not an analyzer decision.",
    "9": "(P) Fixture-prelude vs production-declaration reporting discipline; not an analyzer decision.",
    "10": "Pending GLP-2 classification/parity.",
    "10a": "Pending GLP-2 classification/parity.",
    "11-series": "Pending GLP-2 classification/parity.",
    "12p": "Pending GLP-2 classification/parity.",
    "12q": "Pending GLP-2 classification/parity.",
    "13c": "Pending GLP-3 classification/parity.",
    "13i": "Pending GLP-3 classification/parity.",
    "13y": "Pending GLP-3 classification/parity.",
    "13z": "Pending GLP-3 classification/parity.",
    "14g": "Pending GLP-3 classification/parity.",
    "15u": "Pending GLP-2 classification/parity.",
    "110": "Pending GLP-2 classification/parity.",
}


def check_gateway_lean_parity(
    rules: list[dict[str, object]],
    exempt: dict[str, str],
) -> list[str]:
    """Return a list of violation messages (empty iff every gateway rule is
    covered by a `QCore.*` citation or a valid non-stale exemption)."""
    errors: list[str] = []
    gateway_ids: set[str] = set()

    for rule in rules:
        if rule.get("topic") != "gateway":
            continue
        rid = str(rule["id"])
        body = str(rule["body"])
        gateway_ids.add(rid)
        has_qcore = bool(QCORE_MODULE_RE.search(body))
        if has_qcore:
            if rid in exempt:
                errors.append(
                    f"stale exemption: gateway rule `{rid}` now names a QCore.* module; "
                    "remove it from EXEMPT_GATEWAY_RULES"
                )
        else:
            if rid not in exempt:
                errors.append(
                    f"missing Lean parity: gateway rule `{rid}` names no QCore.* module "
                    "and is not in EXEMPT_GATEWAY_RULES"
                )
            elif not isinstance(exempt[rid], str) or not exempt[rid].strip():
                errors.append(
                    f"empty exemption reason for gateway rule `{rid}`"
                )

    for rid in sorted(exempt):
        if rid not in gateway_ids:
            errors.append(
                f"unknown exemption: `{rid}` in EXEMPT_GATEWAY_RULES is not a topic: gateway rule"
            )

    return errors


class GatewayLeanParityMetaTest(unittest.TestCase):
    def test_tracked_gateway_rules_have_lean_parity_or_exemption(self) -> None:
        agents_dir = REPO_ROOT / "docs/agents"
        files = listed_files(agents_dir)
        rules = [parse_rule(path) for path in rule_paths(files, agents_dir)]
        errors = check_gateway_lean_parity(rules, EXEMPT_GATEWAY_RULES)
        self.assertEqual(errors, [], "\n".join(errors))

    def test_fail_closed_missing_module_not_exempt_fails(self) -> None:
        synthetic = [
            {
                "id": "999",
                "topic": "gateway",
                "body": "999. A decision rule with no Lean module.",
            }
        ]
        errors = check_gateway_lean_parity(synthetic, {})
        self.assertTrue(
            any("missing Lean parity" in err and "999" in err for err in errors),
            f"expected missing-parity error, got {errors!r}",
        )

    def test_fail_closed_stale_exemption_fails(self) -> None:
        synthetic = [
            {
                "id": "999",
                "topic": "gateway",
                "body": "999. Now covered by `QCore.SomeModule`.",
            }
        ]
        errors = check_gateway_lean_parity(synthetic, {"999": "(P) old reason"})
        self.assertTrue(
            any("stale exemption" in err and "999" in err for err in errors),
            f"expected stale-exemption error, got {errors!r}",
        )

    def test_fail_closed_unknown_exemption_and_empty_reason_fail(self) -> None:
        synthetic = [
            {
                "id": "998",
                "topic": "gateway",
                "body": "998. A process rule with blank reason.",
            }
        ]
        errors = check_gateway_lean_parity(
            synthetic,
            {"998": "   ", "997": "(P) nonexistent"},
        )
        self.assertTrue(
            any("empty exemption reason" in err and "998" in err for err in errors),
            f"expected empty-reason error, got {errors!r}",
        )
        self.assertTrue(
            any("unknown exemption" in err and "997" in err for err in errors),
            f"expected unknown-exemption error, got {errors!r}",
        )


if __name__ == "__main__":
    unittest.main()
