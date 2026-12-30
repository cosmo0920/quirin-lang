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

"""Enrollment and schema meta-test for the shared adversarial corpus (card TA-1).

Plan direction B:
1. Validates `crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json`
   (schema, unique IDs, >= 20 cases, `allowed_verdicts` subset of
   `{"Pending", "Unknown", "Unsafe"}`, valid `rule_refs` resolving to tracked gateway rules
   or tracked `proof/QCore/*.lean` modules).
2. Validates `crates/qcore-c-gateway/tests/support/rule_entry_points.rs` covers
   every rule in `crates/gateway-rules/registry.toml` and only references known
   adversarial case IDs.
3. Enforces enrollment: every gateway rule (`docs/agents/rules/*.md` with
   `topic: gateway`, or `crates/gateway-rules/registry.toml`) not in the frozen
   base allowlist `LEGACY_BASELINE_GATEWAY_RULES` must be referenced in
   `adversarial_never_safe.json`'s `rule_refs` AND registered in
   `rule_entry_points.rs`.
4. Includes fail-closed self-tests injecting synthetic unenrolled rules and
   invalid corpus entries.

Tracked-file discovery uses `scripts/tests/tracked_files.py` exclusively
(constraint 29 / W45-TEST-HYGIENE).
"""

import json
import re
import sys
import tomllib
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import tracked_files as tf  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[2]
CORPUS_PATH = REPO_ROOT / "crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json"
SAFE_PINS_PATH = REPO_ROOT / "crates/qcore-c-gateway/tests/fixtures/safe_by_design_pins.json"
ENTRY_POINTS_PATH = REPO_ROOT / "crates/qcore-c-gateway/tests/support/rule_entry_points.rs"
REGISTRY_PATH = REPO_ROOT / "crates/gateway-rules/registry.toml"
RULES_DIR = REPO_ROOT / "docs/agents/rules"
PROOF_QCORE_DIR = REPO_ROOT / "proof/QCore"

# Frozen set of 266 gateway rule IDs present on TA-1's base revision 3c2a20cb0
# (fix/main-ci-bc3d7de08). Produced once by taking the union of:
#   - stems of tracked `docs/agents/rules/*.md` whose YAML front matter has
#     `topic: gateway` (264 files, ending at rule 117), and
#   - `[[rule]]` `id` values in `crates/gateway-rules/registry.toml` (25 rules,
#     adding W43-INDEX-TRAVERSAL and W44-INDIRECT-CALL-ARGUMENT-ACCESS).
#
# Do NOT append new rules to this allowlist. Any new gateway rule added after
# 3c2a20cb0 must instead be enrolled in `adversarial_never_safe.json` and
# `crates/qcore-c-gateway/tests/support/rule_entry_points.rs`.
LEGACY_BASELINE_GATEWAY_RULES = frozenset({
    "10", "105", "109", "10a", "10b", "10c", "10d", "10e", "10f", "10g", "10h",
    "10i", "10j", "10k", "10l", "10m", "10n", "10o", "10p", "10q", "10r", "10s",
    "10t", "10u", "10v", "10w", "10x", "10y", "10z", "11-series", "110", "111",
    "112", "113", "114", "115", "116", "117", "11a", "11b", "11c", "11d", "11e",
    "11f", "11g", "11h", "11i", "11j", "11k", "11l", "11m", "11n", "11o", "11p",
    "11q", "11r", "11s", "11t", "11u", "11v", "11w", "11x", "11y", "11z", "12c",
    "12d", "12e", "12f", "12g", "12h", "12i", "12j", "12k", "12l", "12m", "12n",
    "12o", "12p", "12q", "12r", "12s", "12t", "12u", "12v", "12w", "12x", "12y",
    "12z", "13a", "13b", "13c", "13d", "13e", "13f", "13g", "13h", "13i", "13j",
    "13k", "13l", "13m", "13n", "13o", "13p", "13q", "13r", "13s", "13t", "13u",
    "13v", "13w", "13x", "13y", "13z", "14a", "14b", "14c", "14d", "14e", "14f",
    "14g", "14h", "14i", "14j", "14k", "14l", "14m", "14n", "14o", "14p", "14q",
    "14r", "14s", "14t", "14u", "14v", "14w", "14x", "14y", "14z", "15q", "15r",
    "15s", "15t", "15u", "15w", "15x", "15y", "15z", "30", "31", "32", "32a",
    "33", "34", "35", "36", "36a", "36b", "36c", "37", "38", "38a", "38b", "38c",
    "38d", "38e", "38f", "38g", "38h", "38i", "38j", "38k", "39", "4", "40",
    "41", "42", "43", "44", "46", "48", "49", "4a", "4b", "4c", "5", "50", "51",
    "52", "53", "54", "57", "5a", "5b", "5c", "5d", "5e", "5f", "5g", "5h", "5i",
    "5j", "5k", "5l", "6", "61", "62", "63", "66", "67", "68", "69", "7", "70",
    "71", "71a", "71b", "72", "74", "74a", "74b", "74c", "74d", "74e", "74f",
    "74g", "74h", "74i", "74j", "74k", "74l", "74m", "74n", "74o", "74p", "74r",
    "74s", "74t", "74u", "74v", "74w", "74x", "74y", "74z", "75", "77", "78",
    "79", "8", "81", "82", "83", "84", "85", "86", "89", "9", "90", "91", "92",
    "93", "94", "96", "W43-INDEX-TRAVERSAL", "W44-INDIRECT-CALL-ARGUMENT-ACCESS",
})

ALLOWED_VERDICTS = frozenset({"Pending", "Unknown", "Unsafe"})
ALLOWED_STATUSES = frozenset({"enforced", "open-finding"})


def discover_gateway_rule_docs():
    """Return the set of tracked `docs/agents/rules/<id>.md` stems with `topic: gateway`."""
    rule_ids = set()
    for path in tf.tracked_files(RULES_DIR):
        if path.suffix != ".md" or path.name == "README.md":
            continue
        head = path.read_text(encoding="utf-8")[:500]
        if "\ntopic: gateway\n" in head:
            rule_ids.add(path.stem)
    return rule_ids


def discover_registry_rule_ids():
    """Return the set of `[[rule]]` IDs from `crates/gateway-rules/registry.toml`."""
    data = tomllib.loads(REGISTRY_PATH.read_text(encoding="utf-8"))
    return {entry["id"] for entry in data.get("rule", [])}


def discover_lean_qcore_modules():
    """Return tracked `QCore.<Module>` names from `proof/QCore/*.lean`."""
    modules = set()
    for rel in tf.tracked_relative(PROOF_QCORE_DIR):
        if not rel.endswith(".lean"):
            continue
        mod_path = rel[:-len(".lean")].replace("/", ".")
        modules.add(f"QCore.{mod_path}")
    return modules


def parse_rule_entry_points(text):
    """Extract registered `(rule_id -> [case_id, ...])` from `rule_entry_points.rs`."""
    block_re = re.compile(
        r'RuleEntryPoint\s*\{\s*'
        r'rule_id:\s*"([^"]+)",\s*'
        r'entry_point:\s*"[^"]+",\s*'
        r'adversarial_case_ids:\s*&\[([^\]]*)\],?\s*'
        r'\}',
        re.DOTALL,
    )
    entries = {}
    for match in block_re.finditer(text):
        rule_id = match.group(1)
        case_ids = re.findall(r'"([^"]+)"', match.group(2))
        if rule_id in entries:
            raise AssertionError(f"duplicate rule_id `{rule_id}` in rule_entry_points.rs")
        entries[rule_id] = case_ids
    return entries


def validate_corpus(corpus, known_rules, known_lean_modules):
    """Validate corpus structure and rule/Lean references. Returns list of errors."""
    errors = []
    if corpus.get("schema_version") != 1:
        errors.append(f"unsupported schema_version: {corpus.get('schema_version')!r}")
    cases = corpus.get("cases")
    if not isinstance(cases, list) or len(cases) < 20:
        count = len(cases) if isinstance(cases, list) else "non-list"
        errors.append(f"adversarial corpus must contain >= 20 cases (found {count})")
        return errors

    seen_ids = set()
    for idx, case in enumerate(cases):
        case_id = case.get("id", f"<index {idx}>")
        if case_id in seen_ids:
            errors.append(f"duplicate case id `{case_id}`")
        seen_ids.add(case_id)

        verdicts = case.get("allowed_verdicts")
        if not isinstance(verdicts, list) or not verdicts:
            errors.append(f"case `{case_id}`: allowed_verdicts must be a non-empty list")
        else:
            invalid = [v for v in verdicts if v not in ALLOWED_VERDICTS]
            if invalid:
                errors.append(
                    f"case `{case_id}`: allowed_verdicts contains disallowed value(s) {invalid!r} "
                    "(only 'Pending', 'Unknown' and 'Unsafe' are permitted)"
                )

        status = case.get("status", "enforced")
        if status not in ALLOWED_STATUSES:
            errors.append(f"case `{case_id}`: invalid status {status!r}")
        elif status == "open-finding":
            diag = case.get("diagnosis")
            if not isinstance(diag, str) or not diag.strip():
                errors.append(f"case `{case_id}`: open-finding requires a non-empty diagnosis")

        rule_refs = case.get("rule_refs")
        if not isinstance(rule_refs, list) or not rule_refs:
            errors.append(f"case `{case_id}`: rule_refs must be a non-empty list")
        else:
            for ref in rule_refs:
                if ref.startswith("QCore."):
                    if ref not in known_lean_modules:
                        errors.append(
                            f"case `{case_id}`: rule_ref `{ref}` does not match any tracked "
                            "Lean module under proof/QCore/"
                        )
                elif ref not in known_rules:
                    errors.append(
                        f"case `{case_id}`: rule_ref `{ref}` does not match any tracked "
                        "gateway rule in docs/agents/rules/ or crates/gateway-rules/registry.toml"
                    )

        pending = case.get("pending_rule_refs", [])
        if not isinstance(pending, list) or not all(isinstance(x, str) and x for x in pending):
            errors.append(f"case `{case_id}`: pending_rule_refs must be a list of non-empty strings")

    return errors


def check_enrollment(active_rules, registry_rules, corpus, entry_points, legacy_allowlist):
    """Check that every non-legacy gateway rule is enrolled in both corpus and entry_points."""
    errors = []
    corpus_rule_refs = set()
    corpus_case_ids = set()
    for case in corpus.get("cases", []):
        corpus_case_ids.add(case["id"])
        corpus_rule_refs.update(case.get("rule_refs", []))

    for reg_id in sorted(registry_rules):
        if reg_id not in entry_points:
            errors.append(
                f"registry rule `{reg_id}` is missing from "
                "crates/qcore-c-gateway/tests/support/rule_entry_points.rs"
            )

    for rule_id, case_ids in sorted(entry_points.items()):
        for cid in case_ids:
            if cid not in corpus_case_ids:
                errors.append(
                    f"rule_entry_points.rs rule `{rule_id}` references unknown case `{cid}`"
                )

    new_rules = sorted(active_rules - legacy_allowlist)
    for rule_id in new_rules:
        if rule_id not in corpus_rule_refs:
            errors.append(
                f"unenrolled gateway rule `{rule_id}`: add at least one adversarial "
                "must-never-be-Safe case citing it in "
                "crates/qcore-c-gateway/tests/fixtures/adversarial_never_safe.json"
            )
        if rule_id not in entry_points:
            errors.append(
                f"unenrolled gateway rule `{rule_id}`: register it in "
                "crates/qcore-c-gateway/tests/support/rule_entry_points.rs"
            )
    return errors


def validate_safe_pins(catalog, corpus, known_rules, known_lean_modules):
    """Validate companion Safe-by-design pin list and disjointness from adversarial corpus."""
    errors = []
    if catalog.get("schema_version") != 1:
        errors.append(f"unsupported safe_by_design_pins schema_version: {catalog.get('schema_version')!r}")
    pins = catalog.get("pins")
    if not isinstance(pins, list) or not pins:
        errors.append("safe_by_design_pins.json must contain a non-empty 'pins' list")
        return errors

    corpus_ids = {c.get("id") for c in corpus.get("cases", [])}
    seen_ids = set()
    for idx, pin in enumerate(pins):
        pin_id = pin.get("id", f"<index {idx}>")
        if pin_id in seen_ids:
            errors.append(f"duplicate safe pin id `{pin_id}`")
        seen_ids.add(pin_id)
        if pin_id in corpus_ids:
            errors.append(f"safe pin `{pin_id}` collides with an adversarial corpus case id")

        rule_refs = pin.get("rule_refs")
        if not isinstance(rule_refs, list) or not rule_refs:
            errors.append(f"safe pin `{pin_id}`: rule_refs must be a non-empty list")
        else:
            for ref in rule_refs:
                if ref.startswith("QCore."):
                    if ref not in known_lean_modules:
                        errors.append(
                            f"safe pin `{pin_id}`: rule_ref `{ref}` does not match any tracked "
                            "Lean module under proof/QCore/"
                        )
                elif ref not in known_rules:
                    errors.append(
                        f"safe pin `{pin_id}`: rule_ref `{ref}` does not match any tracked "
                        "gateway rule in docs/agents/rules/ or crates/gateway-rules/registry.toml"
                    )
    return errors


class AdversarialEnrollmentTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.doc_rules = discover_gateway_rule_docs()
        cls.registry_rules = discover_registry_rule_ids()
        cls.active_rules = cls.doc_rules | cls.registry_rules
        cls.lean_modules = discover_lean_qcore_modules()
        cls.corpus = json.loads(CORPUS_PATH.read_text(encoding="utf-8"))
        cls.safe_pins = json.loads(SAFE_PINS_PATH.read_text(encoding="utf-8"))
        cls.entry_points = parse_rule_entry_points(ENTRY_POINTS_PATH.read_text(encoding="utf-8"))

    def test_corpus_schema_and_references_are_valid(self):
        errors = validate_corpus(self.corpus, self.active_rules, self.lean_modules)
        self.assertEqual(errors, [], "\n".join(errors))

    def test_safe_by_design_pins_are_valid(self):
        errors = validate_safe_pins(
            self.safe_pins, self.corpus, self.active_rules, self.lean_modules
        )
        self.assertEqual(errors, [], "\n".join(errors))

    def test_all_post_baseline_gateway_rules_are_enrolled(self):
        errors = check_enrollment(
            self.active_rules,
            self.registry_rules,
            self.corpus,
            self.entry_points,
            LEGACY_BASELINE_GATEWAY_RULES,
        )
        self.assertEqual(errors, [], "\n".join(errors))

    def test_self_check_unenrolled_rule_id_fails_closed(self):
        fake_rule = "999-fake-rule"
        errors = check_enrollment(
            self.active_rules | {fake_rule},
            self.registry_rules,
            self.corpus,
            self.entry_points,
            LEGACY_BASELINE_GATEWAY_RULES,
        )
        self.assertTrue(
            any(fake_rule in e and "adversarial_never_safe.json" in e for e in errors),
            f"expected corpus enrollment failure naming {fake_rule}, got: {errors}",
        )
        self.assertTrue(
            any(fake_rule in e and "rule_entry_points.rs" in e for e in errors),
            f"expected entry_points enrollment failure naming {fake_rule}, got: {errors}",
        )

    def test_self_check_enrolled_new_rule_passes(self):
        fake_rule = "999-fake-rule"
        corpus_copy = json.loads(json.dumps(self.corpus))
        corpus_copy["cases"][0]["rule_refs"].append(fake_rule)
        entry_points_copy = dict(self.entry_points)
        entry_points_copy[fake_rule] = [corpus_copy["cases"][0]["id"]]
        errors = check_enrollment(
            self.active_rules | {fake_rule},
            self.registry_rules,
            corpus_copy,
            entry_points_copy,
            LEGACY_BASELINE_GATEWAY_RULES,
        )
        self.assertEqual(errors, [], "\n".join(errors))

    def test_self_check_safe_in_allowed_verdicts_fails_closed(self):
        corpus_copy = json.loads(json.dumps(self.corpus))
        corpus_copy["cases"][0]["allowed_verdicts"] = ["Safe"]
        errors = validate_corpus(corpus_copy, self.active_rules, self.lean_modules)
        self.assertTrue(
            any("allowed_verdicts" in e and "Safe" in e for e in errors),
            f"expected Safe allowed_verdicts rejection, got: {errors}",
        )

    def test_self_check_unknown_rule_ref_fails_closed(self):
        corpus_copy = json.loads(json.dumps(self.corpus))
        corpus_copy["cases"][0]["rule_refs"].append("nonexistent-rule-9999")
        corpus_copy["cases"][0]["rule_refs"].append("QCore.NonexistentLeanModule")
        errors = validate_corpus(corpus_copy, self.active_rules, self.lean_modules)
        self.assertTrue(
            any("nonexistent-rule-9999" in e for e in errors),
            f"expected unknown rule_ref rejection, got: {errors}",
        )
        self.assertTrue(
            any("QCore.NonexistentLeanModule" in e for e in errors),
            f"expected unknown Lean module rejection, got: {errors}",
        )

    def test_self_check_open_finding_without_diagnosis_fails_closed(self):
        corpus_copy = json.loads(json.dumps(self.corpus))
        corpus_copy["cases"][0]["status"] = "open-finding"
        corpus_copy["cases"][0].pop("diagnosis", None)
        errors = validate_corpus(corpus_copy, self.active_rules, self.lean_modules)
        self.assertTrue(
            any("diagnosis" in e for e in errors),
            f"expected missing diagnosis rejection, got: {errors}",
        )


if __name__ == "__main__":
    unittest.main()
