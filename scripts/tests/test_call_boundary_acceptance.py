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

"""Card CALL-BOUNDARY-RELATION-DESIGN: the acceptance comparison skeleton
(`scripts/call_boundary_acceptance.py`) is fail-closed. A Safe invalid
control, a Safe row that sheds a premise, a missing row and a changed source
revision fail the run; a row without accounts reads `unavailable`, never
matched or equivalent."""

import contextlib
import copy
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import call_boundary_acceptance as tool  # noqa: E402

sys.path.insert(0, str(Path(__file__).resolve().parent))
from tracked_files import tracked_files  # noqa: E402

REV = "046accf6"
TAKE = [{"callee": "rp_take", "line": 3, "exits": [
    {"class": "eq 0", "result": "none", "duties": {"p": "consumed"}},
    {"class": "ne 0", "result": "none", "duties": {"p": "owned"}},
]}]


def row(function, status, accounts=None, premises=(), diagnostics=()):
    out = {"function": function, "status": status,
           "diagnostics": [{"line": 1, "description": d} for d in diagnostics]}
    if accounts is not None:
        out["call_boundaries"] = accounts
    if premises:
        out["rule_obligations"] = {"premises": [{"rule": "37", "name": p} for p in premises], "open": []}
    return out


def report(*functions, revision=REV):
    return {"fluent_bit_revision": revision, "units": [{"file": "a.c", "functions": list(functions)}]}


def case(case_id, function, kind, **extra):
    return {"id": case_id, "case": "2", "kind": kind,
            "row": {"file": "a.c", "function": function, "occurrence": 1}, **extra}


def manifest(cases, groups=()):
    return {"schema": tool.MANIFEST_SCHEMA, "profile": "synthetic", "source_revision": REV,
            "cases": list(cases), "equivalence_groups": list(groups)}


POST = {"callee": "rp_take", "class": "eq 0", "duties": {"p": "consumed"}}


class CallBoundaryAcceptance(unittest.TestCase):
    def test_a_matched_positive_and_a_refused_control(self):
        m = manifest([case("direct", "direct", "positive", postconditions=[POST]),
                      case("freed-on-transfer", "bad", "invalid-control")])
        base = report(row("direct", "Unknown"), row("bad", "Unknown"))
        tip = report(row("direct", "Safe", TAKE), row("bad", "Unsafe", TAKE))
        result, code = tool.compare(m, base, tip)
        self.assertEqual(code, 0, result["failures"])
        self.assertEqual(result["postconditions"], {"matched": 1})
        self.assertEqual(result["transitions"], {"Unknown -> Safe": 1, "Unknown -> Unsafe": 1})
        self.assertEqual(result["invalid_controls"], {"total": 1, "false_safe": []})

    def test_a_safe_invalid_control_fails_the_run(self):
        m = manifest([case("ctl", "bad", "invalid-control")])
        result, code = tool.compare(m, report(row("bad", "Unknown")), report(row("bad", "Safe")))
        self.assertEqual(code, 1)
        self.assertEqual(result["invalid_controls"]["false_safe"], ["ctl"])

    def test_a_row_without_accounts_is_unavailable(self):
        m = manifest([case("direct", "direct", "positive", postconditions=[POST])])
        result, code = tool.compare(m, report(row("direct", "Safe")), report(row("direct", "Safe")))
        self.assertEqual(code, 0)
        self.assertEqual(result["postconditions"], {"unavailable": 1})

    def test_a_different_duty_is_unmatched(self):
        wrong = copy.deepcopy(TAKE)
        wrong[0]["exits"][0]["duties"] = {"p": "released"}
        m = manifest([case("direct", "direct", "positive", postconditions=[POST])])
        result, _ = tool.compare(m, report(row("direct", "Safe")), report(row("direct", "Safe", wrong)))
        self.assertEqual(result["postconditions"], {"unmatched": 1})

    def test_a_safe_row_that_sheds_a_premise_fails(self):
        m = manifest([case("w", "w", "positive")])
        base = report(row("w", "Safe", premises=["asserted_allocation"]))
        result, code = tool.compare(m, base, report(row("w", "Safe")))
        self.assertEqual(code, 1)
        self.assertEqual(result["assumptions"], {"lost": 1, "preserved": 0})
        listed = manifest([case("w", "w", "positive", assumptions=["rule:37:asserted_allocation"])])
        _, code = tool.compare(listed, report(row("w", "Unknown")), report(row("w", "Safe")))
        self.assertEqual(code, 1)

    def test_abstentions_need_a_non_safe_non_unsafe_row_with_the_reason(self):
        m = manifest([case("init", "init", "abstention", reason="relational-untested"),
                      case("other", "other", "abstention")])
        base = report(row("init", "Unknown"), row("other", "Unknown"))
        tip = report(row("init", "Unknown", diagnostics=["relational-untested: rp_take"]),
                     row("other", "Unsafe"))
        result, code = tool.compare(m, base, tip)
        self.assertEqual(code, 0)
        self.assertEqual(result["abstentions"], {"correct": 1, "incorrect": ["other"]})

    def test_missing_rows_and_a_changed_revision_fail(self):
        m = manifest([case("gone", "gone", "positive")])
        _, code = tool.compare(m, report(row("gone", "Safe")), report())
        self.assertEqual(code, 1)
        m = manifest([case("x", "x", "positive")])
        result, code = tool.compare(m, report(row("x", "Safe")), report(row("x", "Safe"), revision="66910c10"))
        self.assertEqual(code, 1)
        self.assertIn("source revision", result["failures"][0])

    def test_wrapper_equivalence_compares_duties_not_only_verdicts(self):
        wrapped = [{"callee": "w_take", "line": 9, "exits": [
            {"class": "eq 0", "result": "none", "duties": {"item": "consumed"}},
            {"class": "ne 0", "result": "none", "duties": {"item": "owned"}},
        ]}]
        group = {"id": "take", "members": [
            {"case": "direct", "callee": "rp_take", "formal_map": {"p": "V"}},
            {"case": "wrapper", "callee": "w_take", "formal_map": {"item": "V"}},
        ]}
        cases = [case("direct", "direct", "positive"), case("wrapper", "wrapper", "positive")]
        base = report(row("direct", "Safe"), row("wrapper", "Safe"))
        tip = report(row("direct", "Safe", TAKE), row("wrapper", "Safe", wrapped))
        result, _ = tool.compare(manifest(cases, [group]), base, tip)
        self.assertEqual(result["equivalence"][0]["result"], "equivalent")
        # Both rows Safe, but the wrapper releases where the base transfers.
        dropped = copy.deepcopy(wrapped)
        dropped[0]["exits"][1]["duties"] = {"item": "released"}
        tip = report(row("direct", "Safe", TAKE), row("wrapper", "Safe", dropped))
        result, _ = tool.compare(manifest(cases, [group]), base, tip)
        self.assertEqual(result["equivalence"][0]["result"], "differs")
        # A premise one member carries and the other drops differs too.
        tip = report(row("direct", "Safe", TAKE, premises=["link"]), row("wrapper", "Safe", wrapped))
        result, _ = tool.compare(manifest(cases, [group]), base, tip)
        self.assertEqual(result["equivalence"][0]["result"], "differs")
        # Without accounts the group is never equivalent.
        result, _ = tool.compare(manifest(cases, [group]), base, base)
        self.assertEqual(result["equivalence"][0]["result"], "unavailable")

    def test_ill_formed_input_exits_2(self):
        with tempfile.TemporaryDirectory() as directory:
            paths = {}
            for name, data in (("m", {"schema": "other"}), ("b", report()), ("t", report())):
                paths[name] = Path(directory, f"{name}.json")
                paths[name].write_text(json.dumps(data), encoding="utf-8")
            stderr = io.StringIO()
            with contextlib.redirect_stderr(stderr):
                code = tool.main(["--manifest", str(paths["m"]), "--base", str(paths["b"]), "--tip", str(paths["t"])])
            self.assertEqual(code, 2)
            self.assertIn("manifest keys", stderr.getvalue())

    def test_extract_keeps_every_occurrence_of_a_named_function(self):
        full = {"source_revision": REV, "units": [
            {"file": "a.c", "functions": [row("f", "Safe"), row("g", "Unknown"), row("f", "Unknown")]},
            {"file": "b.c", "functions": [row("f", "Safe")]}]}
        second = case("second", "f", "positive")
        second["row"]["occurrence"] = 2
        out = tool.extract(full, manifest([second]))
        self.assertEqual(out["source_revision"], REV)
        self.assertEqual([u["file"] for u in out["units"]], ["a.c"])
        self.assertEqual([f["function"] for f in out["units"][0]["functions"]], ["f", "f"])
        result, code = tool.compare(manifest([second]), out, out)
        self.assertEqual(code, 0, result["failures"])
        self.assertEqual(result["unresolved"], [{"id": "second", "kind": "positive", "status": "Unknown", "reasons": []}])

    def test_a_file_in_two_units_keeps_both_rows(self):
        # Two compile tasks of one file: occurrence counts across the units.
        two = {"fluent_bit_revision": REV, "units": [
            {"file": "a.c", "functions": [row("f", "Unknown")]},
            {"file": "a.c", "functions": [row("f", "Safe")]}]}
        second = case("second", "f", "positive")
        second["row"]["occurrence"] = 2
        result, code = tool.compare(manifest([case("first", "f", "positive"), second]), two, two)
        self.assertEqual(code, 0, result["failures"])
        self.assertEqual([c["move"] for c in result["cases"]], ["Unknown -> Unknown", "Safe -> Safe"])
        out = tool.extract(two, manifest([second]))
        self.assertEqual([f["status"] for u in out["units"] for f in u["functions"]], ["Unknown", "Safe"])

    def test_the_fixture_revision_moves_with_any_fixture_byte(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "case").mkdir()
            (root / "case" / "a.c").write_text("int a;\n", encoding="utf-8")
            first = tool.fixtures_revision(root)
            (root / "case" / "a.c").write_text("int b;\n", encoding="utf-8")
            self.assertNotEqual(tool.fixtures_revision(root), first)
            (root / "case" / "a.c").write_text("int a;\n", encoding="utf-8")
            self.assertEqual(tool.fixtures_revision(root), first)
            (root / "case" / "b.c").write_text("", encoding="utf-8")
            self.assertNotEqual(tool.fixtures_revision(root), first)

    def test_fixtures_revision_follows_shared_checkout_digest_rule(self):
        """Card CHECKOUT-CRLF-DIGEST-PYTHON-ALL-HOST: raw bytes everywhere;
        only on Windows (`sys.platform == 'win32'`) is each CR immediately
        preceding LF removed. A CR-altered file is refused off Windows, and
        a lone CR, trailing CR, or doubled CR is refused on every host."""
        lf_bytes = b"int a;\nint b;\n"
        crlf_bytes = b"int a;\r\nint b;\r\n"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "case").mkdir()
            target = root / "case" / "a.c"
            target.write_bytes(lf_bytes)

            with patch.object(sys, "platform", "linux"):
                lf_rev_unix = tool.fixtures_revision(root)
            with patch.object(sys, "platform", "win32"):
                lf_rev_win = tool.fixtures_revision(root)
            self.assertEqual(lf_rev_unix, lf_rev_win)
            self.assertEqual(tool.fixtures_revision(root, windows=False), lf_rev_unix)
            self.assertEqual(tool.fixtures_revision(root, windows=True), lf_rev_unix)

            # CRLF translation matches only on Windows.
            target.write_bytes(crlf_bytes)
            with patch.object(sys, "platform", "linux"):
                self.assertNotEqual(tool.fixtures_revision(root), lf_rev_unix)
            with patch.object(sys, "platform", "win32"):
                self.assertEqual(tool.fixtures_revision(root), lf_rev_unix)
            self.assertNotEqual(tool.fixtures_revision(root, windows=False), lf_rev_unix)
            self.assertEqual(tool.fixtures_revision(root, windows=True), lf_rev_unix)

            # Lone CR, trailing CR, CRLF + trailing CR, and CR + CRLF never match.
            for altered in (
                b"int a;\rint b;\n",
                b"int a;\nint b;\n\r",
                b"int a;\r\nint b;\r",
                b"int a;\r\r\nint b;\r\n",
            ):
                target.write_bytes(altered)
                for plat in ("linux", "win32"):
                    with patch.object(sys, "platform", plat):
                        self.assertNotEqual(tool.fixtures_revision(root), lf_rev_unix,
                                            f"{plat}: {altered!r} must not match LF pin")
                self.assertNotEqual(tool.fixtures_revision(root, windows=False), lf_rev_unix)
                self.assertNotEqual(tool.fixtures_revision(root, windows=True), lf_rev_unix)


REPO = Path(__file__).resolve().parents[2]
ACCEPTANCE = REPO / "contract" / "acceptance" / "call-boundary"
FIXTURES = ACCEPTANCE / "fixtures"
RUN = REPO / "docs" / "reports" / "call-boundary-acceptance-harness" / "run"
# Each recorded run: its manifest and the stem of its committed files in RUN
# (`<stem>-base.json`, `<stem>-tip.json`, `<stem>-result.json`, `<stem>.md`).
RECORDED = (
    (ACCEPTANCE / "manifest.json", "fixtures"),
    (ACCEPTANCE / "corpus" / "opt-in-current.json", "opt-in-current"),
    (ACCEPTANCE / "corpus" / "fluent-bit-system.json", "fluent-bit-system"),
)
# The production modules case 1's declarations are copied from, and the
# gateway test fixtures case 2's are.
COPIED_FROM = {
    "case1": [REPO / "providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv",
              REPO / "providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv",
              REPO / "providers/quirin-provider-fluent-bit/contracts/fluent_bit/resource_memory.qv"],
    "case2": [REPO / "crates/qcore-c-gateway/tests/fixtures/contracts/q_base.qv",
              REPO / "crates/qcore-c-gateway/tests/fixtures/contracts/relational_post.qv"],
}
SYNTHETIC = {"sds_peek"}
FLEXIBLE = "    requires resource_revision(flexible);\n"


def _declarations(path):
    import re
    text = path.read_text(encoding="utf-8")
    return {m.group(1): m.group(0) for m in re.finditer(r"^extern fn (\w+)\(.*?^\};", text, re.S | re.M)}


def _strip_comments(text):
    return "\n".join(line.split("//", 1)[0] for line in text.splitlines())


class RecordedAcceptanceRun(unittest.TestCase):
    """Card CALL-BOUNDARY-ACCEPTANCE-HARNESS: the committed fixtures and the
    recorded base/tip runs. The recorded reports are re-read here, not re-run:
    the comparison must pass, reproduce the committed result and table byte
    for byte, and the fixture run must be bound to the fixture bytes."""

    def test_the_manifest_is_bound_to_the_fixture_bytes(self):
        manifest = json.loads((ACCEPTANCE / "manifest.json").read_text(encoding="utf-8"))
        self.assertEqual(manifest["source_revision"], tool.fixtures_revision(FIXTURES),
                         "a fixture changed: re-record the run (README, Re-recording)")

    def test_every_fixture_is_a_case_and_every_case_a_fixture(self):
        manifest = json.loads((ACCEPTANCE / "manifest.json").read_text(encoding="utf-8"))
        named = {case["row"]["file"] for case in manifest["cases"]}
        present = {path.relative_to(ACCEPTANCE).as_posix() for path in tracked_files(FIXTURES)
                   if path.suffix == ".c"}
        self.assertEqual(named, present)
        # The live check finds the fixtures through the recorded report.
        recorded = json.loads((RUN / "fixtures-tip.json").read_text(encoding="utf-8"))
        self.assertEqual(REPO / recorded["acceptance_root"], ACCEPTANCE)

    def test_fixtures_follow_the_windows_rules(self):
        # docs/development/windows-types.md: no hosted header, no plain
        # `long` (only `long long`), sizes through `__SIZE_TYPE__`.
        import re
        for path in tracked_files(FIXTURES):
            if path.suffix not in (".c", ".h"):
                continue
            code = _strip_comments(path.read_text(encoding="utf-8"))
            self.assertNotIn("#include <", code, path)
            self.assertIsNone(re.search(r"\blong\b", code.replace("long long", "")), path)
            self.assertNotRegex(code, r"\bsize_t\s+\w+\s*;|typedef\s+unsigned\s+long", str(path))

    def test_copied_declarations_match_their_sources(self):
        for case, sources in COPIED_FROM.items():
            copies = _declarations(FIXTURES / case / "contracts.qv")
            originals = {}
            for source in sources:
                originals.update(_declarations(source))
            for name, text in copies.items():
                if name in SYNTHETIC:
                    continue
                self.assertIn(FLEXIBLE, text, name)
                self.assertEqual(text.replace(FLEXIBLE, ""), originals.get(name), f"{case}: {name}")

    def test_the_recorded_runs_pass_and_reproduce(self):
        for manifest_path, stem in RECORDED:
            with self.subTest(stem):
                manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
                base = json.loads((RUN / f"{stem}-base.json").read_text(encoding="utf-8"))
                tip = json.loads((RUN / f"{stem}-tip.json").read_text(encoding="utf-8"))
                result, code = tool.compare(manifest, base, tip)
                self.assertEqual(code, 0, result["failures"])
                self.assertEqual(result["invalid_controls"]["false_safe"], [])
                self.assertEqual(set(result["postconditions"]) - {"unavailable"}, set())
                self.assertTrue(all(group["result"] == "unavailable" for group in result["equivalence"]))
                committed = json.loads((RUN / f"{stem}-result.json").read_text(encoding="utf-8"))
                self.assertEqual(json.loads(json.dumps(result)), committed)
                self.assertEqual(tool.markdown(result, manifest), (RUN / f"{stem}.md").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
