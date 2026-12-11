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

"""Meta-test and fail-closed self-tests for gateway verdict locks (card TA-2).

Plan direction C + user decision 3:
1. Validates every tracked `crates/qcore-c-gateway/tests/locks/*.verdicts.lock`
   (canonical JSON formatting, schema, and rule/Lean citations).
2. Enforces user decision 3 enrollment: every tracked top-level
   `crates/qcore-c-gateway/tests/<suite>.rs` not in the frozen
   `LEGACY_UNLOCKED_GATEWAY_TESTS` allowlist must have a tracked lock file.
3. When `QUIRIN_CARD_GATE_BASE` is set, enforces lock diff gates and
   allowlisted-suite verdict-flip detection against that base.
4. Self-tests every fail-closed refusal arm using synthetic lock pairs and
   synthetic diffs (never mutating repo files):
   (a) Unknown -> Safe without rule_citation
   (b) Pending -> Safe without rule_citation
   (c) rule_citation resolving to neither docs/agents/rules/<id>.md nor proof/QCore/<Mod>.lean
   (d) source_sha256 change on a case that stays non-Safe without input_rewritten_under
   (e) non-canonical JSON
   (f) deleting a locked case without a retire reason
   (g) unenrolled new gateway test file name
   (h) flipped pinned verdict in an allowlisted unlocked suite
   (i) fail-closed Clang check in sync
"""

from __future__ import annotations

import copy
import json
import os
import sys
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO_ROOT / "scripts"))
import gateway_verdicts as gv  # noqa: E402

SHA_A = "a" * 64
SHA_B = "b" * 64
SHA_C = "c" * 64


def make_lock(cases: dict, suite: str = "synthetic_suite", retired_cases: dict | None = None) -> dict:
    lock = {
        "schema_version": 1,
        "suite": suite,
        "cases": cases,
    }
    if retired_cases is not None:
        lock["retired_cases"] = retired_cases
    return lock


def make_case(
    verdict: str = "Unknown",
    source_sha256: str = SHA_A,
    contracts_sha256: str = SHA_C,
    rule_citation: str | None = None,
    input_rewritten_under: str | None = None,
    diagnostics: list[str] | None = None,
) -> dict:
    case: dict = {
        "contracts": "synth",
        "contracts_sha256": contracts_sha256,
        "diagnostics": diagnostics if diagnostics is not None else ["unknown_alias:x"],
        "entry": "subject",
        "rule_citation": rule_citation,
        "source_sha256": source_sha256,
        "verdict": verdict,
    }
    if input_rewritten_under is not None:
        case["input_rewritten_under"] = input_rewritten_under
    return case


class GatewayVerdictsRepoTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.known_rules = gv.discover_rule_ids()
        cls.known_lean_modules = gv.discover_lean_modules()
        cls.top_level_tests = gv.discover_top_level_gateway_tests()
        cls.tracked_locks = gv.discover_tracked_locks()

    def test_tracked_locks_are_canonical_and_valid(self):
        self.assertGreaterEqual(
            len(self.tracked_locks),
            5,
            "expected at least the 5 TA-2 pilot verdict locks",
        )
        all_errors = []
        for suite, lock_path in sorted(self.tracked_locks.items()):
            raw = lock_path.read_text(encoding="utf-8")
            _, errors = gv.validate_lock_text(
                raw, suite, self.known_rules, self.known_lean_modules
            )
            all_errors.extend(errors)
        self.assertEqual(all_errors, [], "\n".join(all_errors))

    def test_gateway_integration_test_enrollment(self):
        errors = gv.check_enrollment(
            self.top_level_tests,
            set(self.tracked_locks.keys()),
            gv.LEGACY_UNLOCKED_GATEWAY_TESTS,
        )
        self.assertEqual(errors, [], "\n".join(errors))

    def test_cli_check_passes(self):
        base = os.environ.get("QUIRIN_CARD_GATE_BASE") or None
        self.assertEqual(gv.cmd_check(base), 0)


class GatewayVerdictsSelfTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.known_rules = gv.discover_rule_ids()
        cls.known_lean_modules = gv.discover_lean_modules()
        cls.valid_rule = "118"
        cls.valid_lean = "QCore.BoundUntrackedStoreAndAddress"
        assert cls.valid_rule in cls.known_rules, f"expected rule {cls.valid_rule} on base"
        assert cls.valid_lean in cls.known_lean_modules, f"expected {cls.valid_lean} on base"

    def test_a_unknown_to_safe_without_rule_citation_refused(self):
        base = make_lock({"case_1": make_case(verdict="Unknown")})
        new = make_lock({"case_1": make_case(verdict="Safe", diagnostics=[])})
        errors = gv.check_lock_diff(
            "synthetic_suite", base, new, self.known_rules, self.known_lean_modules
        )
        self.assertTrue(
            any("case_1" in e and "Unknown -> Safe" in e and "rule_citation" in e for e in errors),
            f"expected Unknown -> Safe refusal, got: {errors}",
        )

    def test_a_unknown_to_safe_with_valid_rule_or_lean_accepted(self):
        base = make_lock({"case_1": make_case(verdict="Unknown")})
        for citation in (
            self.valid_rule,
            f"docs/agents/rules/{self.valid_rule}.md",
            self.valid_lean,
            "proof/QCore/BoundUntrackedStoreAndAddress.lean",
        ):
            new = make_lock(
                {"case_1": make_case(verdict="Safe", diagnostics=[], rule_citation=citation)}
            )
            errors = gv.check_lock_diff(
                "synthetic_suite", base, new, self.known_rules, self.known_lean_modules
            )
            self.assertEqual(errors, [], f"expected {citation!r} to pass, got: {errors}")

    def test_b_pending_to_safe_without_rule_citation_refused(self):
        base = make_lock({"case_p": make_case(verdict="Pending")})
        new = make_lock({"case_p": make_case(verdict="Safe", diagnostics=[])})
        errors = gv.check_lock_diff(
            "synthetic_suite", base, new, self.known_rules, self.known_lean_modules
        )
        self.assertTrue(
            any("case_p" in e and "Pending -> Safe" in e and "rule_citation" in e for e in errors),
            f"expected Pending -> Safe refusal, got: {errors}",
        )

    def test_c_unresolvable_rule_citation_refused(self):
        base = make_lock({"case_c": make_case(verdict="Unknown")})
        for bad_cit in ("9999-nonexistent", "QCore.NonexistentModule", "README", "docs/agents/rules/README.md"):
            new = make_lock(
                {"case_c": make_case(verdict="Safe", diagnostics=[], rule_citation=bad_cit)}
            )
            diff_errors = gv.check_lock_diff(
                "synthetic_suite", base, new, self.known_rules, self.known_lean_modules
            )
            self.assertTrue(
                any("case_c" in e and bad_cit in e for e in diff_errors),
                f"expected diff refusal for {bad_cit!r}, got: {diff_errors}",
            )
            _, val_errors = gv.validate_lock_text(
                gv.canonical_json(new),
                "synthetic_suite",
                self.known_rules,
                self.known_lean_modules,
            )
            self.assertTrue(
                any("case_c" in e and bad_cit in e for e in val_errors),
                f"expected schema refusal for {bad_cit!r}, got: {val_errors}",
            )

    def test_d_source_sha256_change_on_non_safe_without_input_rewritten_under_refused(self):
        for verdict in ("Unknown", "Unsafe"):
            base = make_lock({"case_rw": make_case(verdict=verdict, source_sha256=SHA_A)})
            new = make_lock({"case_rw": make_case(verdict=verdict, source_sha256=SHA_B)})
            errors = gv.check_lock_diff(
                "synthetic_suite", base, new, self.known_rules, self.known_lean_modules
            )
            self.assertTrue(
                any("case_rw" in e and "input_rewritten_under" in e for e in errors),
                f"expected input_rewritten_under refusal for {verdict}, got: {errors}",
            )

            # Providing a valid rule citation passes.
            new_ok = make_lock(
                {
                    "case_rw": make_case(
                        verdict=verdict,
                        source_sha256=SHA_B,
                        input_rewritten_under=self.valid_rule,
                    )
                }
            )
            errors_ok = gv.check_lock_diff(
                "synthetic_suite", base, new_ok, self.known_rules, self.known_lean_modules
            )
            self.assertEqual(errors_ok, [], f"expected valid rewrite to pass: {errors_ok}")

            # Providing an invalid rule citation fails closed.
            new_bad = make_lock(
                {
                    "case_rw": make_case(
                        verdict=verdict,
                        source_sha256=SHA_B,
                        input_rewritten_under="nonexistent-rule-999",
                    )
                }
            )
            errors_bad = gv.check_lock_diff(
                "synthetic_suite", base, new_bad, self.known_rules, self.known_lean_modules
            )
            self.assertTrue(
                any("nonexistent-rule-999" in e for e in errors_bad),
                f"expected invalid input_rewritten_under refusal, got: {errors_bad}",
            )

    def test_e_non_canonical_json_refused(self):
        lock = make_lock({"case_1": make_case(verdict="Safe", diagnostics=[])})
        compact = json.dumps(lock) + "\n"
        no_trailing_nl = gv.canonical_json(lock).rstrip("\n")
        crlf = gv.canonical_json(lock).replace("\n", "\r\n")
        for label, bad_raw in (
            ("compact", compact),
            ("no_trailing_nl", no_trailing_nl),
            ("crlf", crlf),
        ):
            _, errors = gv.validate_lock_text(
                bad_raw, "synthetic_suite", self.known_rules, self.known_lean_modules
            )
            self.assertTrue(
                any("non-canonical JSON" in e for e in errors),
                f"expected non-canonical JSON refusal for {label}, got: {errors}",
            )

    def test_f_deleting_locked_case_without_retire_reason_refused(self):
        base = make_lock(
            {
                "case_keep": make_case(verdict="Safe", diagnostics=[]),
                "case_drop": make_case(verdict="Unknown"),
            }
        )
        new_unretired = make_lock({"case_keep": make_case(verdict="Safe", diagnostics=[])})
        errors = gv.check_lock_diff(
            "synthetic_suite", base, new_unretired, self.known_rules, self.known_lean_modules
        )
        self.assertTrue(
            any("case_drop" in e and "retire reason" in e for e in errors),
            f"expected retire-reason refusal, got: {errors}",
        )

        # With a non-empty retire reason in retired_cases, deletion is accepted.
        new_retired = make_lock(
            {"case_keep": make_case(verdict="Safe", diagnostics=[])},
            retired_cases={
                "case_drop": {
                    "reason": "superseded by targeted fixture in card X",
                    "rule_citation": self.valid_rule,
                }
            },
        )
        errors_ok = gv.check_lock_diff(
            "synthetic_suite", base, new_retired, self.known_rules, self.known_lean_modules
        )
        self.assertEqual(errors_ok, [], f"expected retired case to pass, got: {errors_ok}")

    def test_g_new_unenrolled_gateway_test_file_refused(self):
        fake_new = "fake_new_gateway_suite"
        top_level = gv.discover_top_level_gateway_tests() | {fake_new}
        locks = set(gv.discover_tracked_locks().keys())
        errors = gv.check_enrollment(top_level, locks, gv.LEGACY_UNLOCKED_GATEWAY_TESTS)
        self.assertTrue(
            any(fake_new in e and ".verdicts.lock" in e for e in errors),
            f"expected unenrolled suite refusal naming {fake_new}, got: {errors}",
        )

        # Adding a lock for the fake new suite clears the enrollment error.
        errors_ok = gv.check_enrollment(
            top_level, locks | {fake_new}, gv.LEGACY_UNLOCKED_GATEWAY_TESTS
        )
        self.assertEqual(errors_ok, [], f"expected enrolled suite to pass, got: {errors_ok}")

    def test_h_flipped_verdict_in_allowlisted_suite_without_lock_refused(self):
        allowlist = frozenset({"legacy_demo_suite"})
        flip_diff = "\n".join(
            [
                "diff --git a/crates/qcore-c-gateway/tests/legacy_demo_suite.rs b/crates/qcore-c-gateway/tests/legacy_demo_suite.rs",
                "--- a/crates/qcore-c-gateway/tests/legacy_demo_suite.rs",
                "+++ b/crates/qcore-c-gateway/tests/legacy_demo_suite.rs",
                "@@ -40,1 +40,1 @@",
                '-    assert_eq!(status, "Unknown");',
                '+    assert_eq!(status, "Safe");',
            ]
        )
        errors = gv.check_unlocked_verdict_flips(flip_diff, set(), allowlist)
        self.assertTrue(
            any("legacy_demo_suite" in e and ".verdicts.lock" in e for e in errors),
            f"expected flipped allowlisted suite refusal, got: {errors}",
        )

        # Once migrated (has a lock), the check passes.
        self.assertEqual(
            gv.check_unlocked_verdict_flips(flip_diff, {"legacy_demo_suite"}, allowlist),
            [],
        )

        # A comment-only edit does not falsely trip.
        comment_diff = "\n".join(
            [
                "diff --git a/crates/qcore-c-gateway/tests/legacy_demo_suite.rs b/crates/qcore-c-gateway/tests/legacy_demo_suite.rs",
                "--- a/crates/qcore-c-gateway/tests/legacy_demo_suite.rs",
                "+++ b/crates/qcore-c-gateway/tests/legacy_demo_suite.rs",
                "@@ -10,1 +10,1 @@",
                '-    // Previously returned "Unknown"',
                '+    // Now clarifies "Safe" semantics in comment',
            ]
        )
        self.assertEqual(
            gv.check_unlocked_verdict_flips(comment_diff, set(), allowlist),
            [],
        )

    def test_i_sync_require_clang_fails_closed(self):
        with self.assertRaises(RuntimeError):
            gv.require_clang(env={"PATH": ""})
        with self.assertRaises(RuntimeError):
            gv.require_clang(env={"QCORE_CLANG": ""})
        with self.assertRaises(RuntimeError):
            gv.require_clang(env={"QCORE_CLANG": "/nonexistent/clang-binary"})

    def test_merge_observed_into_lock_preserves_and_enforces(self):
        base = make_lock(
            {
                "c1": make_case(verdict="Unknown", source_sha256=SHA_A),
                "c2": make_case(verdict="Safe", source_sha256=SHA_A, diagnostics=[]),
            }
        )
        obs = {
            "c1": {
                "contracts": "synth",
                "contracts_sha256": SHA_C,
                "diagnostics": [],
                "entry": "subject",
                "source_sha256": SHA_A,
                "verdict": "Safe",
            },
            "c2": {
                "contracts": "synth",
                "contracts_sha256": SHA_C,
                "diagnostics": [],
                "entry": "subject",
                "source_sha256": SHA_A,
                "verdict": "Safe",
            },
        }
        # Without --rule: fails closed.
        _, errs = gv.merge_observed_into_lock(
            "synthetic_suite",
            copy.deepcopy(obs),
            base,
            rule=None,
            retire_reason=None,
            known_rules=self.known_rules,
            known_lean_modules=self.known_lean_modules,
        )
        self.assertTrue(any("c1" in e and "--rule" in e for e in errs), errs)

        # With valid --rule: succeeds and records rule_citation.
        merged, errs = gv.merge_observed_into_lock(
            "synthetic_suite",
            copy.deepcopy(obs),
            base,
            rule=self.valid_rule,
            retire_reason=None,
            known_rules=self.known_rules,
            known_lean_modules=self.known_lean_modules,
        )
        self.assertEqual(errs, [])
        self.assertEqual(merged["cases"]["c1"]["rule_citation"], self.valid_rule)


if __name__ == "__main__":
    unittest.main()
