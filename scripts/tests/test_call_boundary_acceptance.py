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

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import call_boundary_acceptance as tool  # noqa: E402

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


if __name__ == "__main__":
    unittest.main()
