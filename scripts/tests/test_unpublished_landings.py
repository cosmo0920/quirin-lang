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

"""Card STATUS-REGROWTH-BY-PREPEND: `scripts/unpublished_landings.py`
generates the unpublished-landings sentence of `docs/STATUS.md` from the
landing gate records and the publication records, in a temporary git
repository, and the committed sentence equals the generated one."""
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import unpublished_landings as ul  # noqa: E402

STATUS = ("# Current status\n\n### Unpublished landings\n\n"
          "<!-- unpublished-landings: hand-written once. -->\nOld sentence.\n"
          "<!-- unpublished-landings:end -->\n\n## Next\n\nKept.\n")


def git(root, *args):
    return subprocess.run(["git", "-C", str(root), "-c", "user.name=Test",
                           "-c", "user.email=test@example.invalid", *args],
                          check=True, capture_output=True, text=True).stdout.strip()


class Repository:
    """A temporary repository with landing gate records and profiles."""

    def __init__(self, directory):
        self.root = Path(directory)
        git(self.root, "init", "-q")
        (self.root / "docs").mkdir()
        (self.root / ul.STATUS).write_text(STATUS)
        self.commit("initial")

    def commit(self, message):
        git(self.root, "add", "-A")
        git(self.root, "commit", "-qm", message, "--allow-empty")
        return git(self.root, "rev-parse", "HEAD")

    def gate(self, directory, note, landing=None, extra=None):
        path = self.root / "docs/reports" / directory / "integration/gate.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        record = {"standing_gate": "pass"}
        if note is not None:
            record["note"] = note
        if landing is not None:
            record["landing"] = landing
        if extra:
            record.update(extra)
        path.write_text(json.dumps(record))

    def landing(self, label, card, directory=None):
        self.gate(directory or card.lower(),
                  f"Landing integrate/{label} (base main 1234567; merges {card} abcdef0, no "
                  "conflicts). Full landing gate on 7654321.")
        return self.commit(f"landing {label}")

    def baseline_history(self, profile, revision, source):
        path = self.root / ul.EVALUATIONS / profile / "evaluation.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        record = json.loads(path.read_text()) if path.is_file() else {
            "name": profile, "baseline_history": []}
        record["baseline_history"].append({
            "sha256": "0" * 64, "measured_revision": revision,
            "reason": f"Landing {revision[:9]} against published 1111111: one row moved.",
            "source": source})
        path.write_text(json.dumps(record))

    def publication(self, revision, bootstrap=False):
        path = self.root / ul.PUBLICATIONS
        path.parent.mkdir(parents=True, exist_ok=True)
        document = json.loads(path.read_text()) if path.is_file() else {
            "schema": ul.PUBLICATIONS_SCHEMA, "publications": []}
        entry = {"revision": revision, "previous": "0" * 40, "published_at": "now",
                 "baseline": "private/x"}
        if bootstrap:
            entry["bootstrap"] = True
        document["publications"].append(entry)
        path.write_text(json.dumps(document))

    def chain_break(self, old_end, decision="user decision 2026-12-03"):
        path = self.root / ul.PUBLICATIONS
        path.parent.mkdir(parents=True, exist_ok=True)
        document = json.loads(path.read_text()) if path.is_file() else {
            "schema": ul.PUBLICATIONS_SCHEMA, "publications": []}
        document["chain_break"] = {"old_chain_end": old_end, "decision": decision}
        path.write_text(json.dumps(document))


class CardNames(unittest.TestCase):
    """The `merges ...` clause of the committed notes' shapes."""

    def test_the_merges_clause_names_the_cards(self):
        cases = {
            "Landing integrate/r13 (base main 0f6e17118; merges, in order, RULE50-X c74ea2139, "
            "MEMBER-Y b3a933f98 and GATE-Z 75f66c905). The second merge conflicted with MEMBER-W "
            "1234567.": ["RULE50-X", "MEMBER-Y", "GATE-Z"],
            "Landing integrate/r16 from main 285f51092: merges THREAD-A-B 6a766cb72 (conflicts "
            "only in ROUTER-ROWS abcdef1; both kept) and CURRENT-C D3 7862cca97 (kept), amendments "
            "applied at 39b1964ac. Later CARD-LATER 1234567.": ["THREAD-A-B", "CURRENT-C D3"],
            "Landing integrate/r15. History: built as integrate/r13 from main 0f6e17118 (merges "
            "CURRENT-C phase 1 3d735b88c, LINK-L 00cf0be02, OPENSSL-P a5d216a24, no conflicts), "
            "gated on 0497a6b8b": ["CURRENT-C phase 1", "LINK-L", "OPENSSL-P"],
            "Landing integrate/r41 (base main 9a769c6b0; merges CG10-SOLE round 3 0111ddf38 in "
            "its merge commit, no conflicts)": ["CG10-SOLE round 3"],
            "Landing integrate/r42 (base main 80d0e2944; merges fix/windows-plain-long-fixtures "
            "8231af235, based on main 9a769c6b0)": [],
            "Landing integrate/r17: the merge of origin/main 285f51092 (W48-A and W48-B)": [],
        }
        for note, cards in cases.items():
            with self.subTest(note[:30]):
                self.assertEqual(ul.cards_of(note), cards)


class Generation(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.repo = Repository(self.directory.name)
        self.root = self.repo.root
        self.git = ul.Git(self.root, untracked=False)

    def tearDown(self):
        self.directory.cleanup()

    def sentence(self):
        _, new, problems = ul.generated_status(self.root, self.git)
        start, end = ul.block_bounds(new)
        return new[start:end].split("\n")[1], problems

    def test_no_record_is_none(self):
        self.assertEqual(self.sentence()[0], "Unpublished landings: none; no landing gate record "
                                             "(`docs/reports/*/integration/gate.json`) exists.")

    def test_landings_after_the_newest_publication_are_unpublished(self):
        first = self.repo.landing("r1", "CARD-ONE")
        self.repo.baseline_history("demo", first, "docs/reports/landing-one/README.md")
        self.repo.baseline_history("other", first, "docs/reports/landing-one/README.md")
        self.repo.commit("record r1's baselines")
        self.repo.landing("r2", "CARD-TWO")
        note = ("Landing integrate/r3 (base main 1234567; merges CARD-THREE-A 1111111, "
                "CARD-THREE-B 2222222).")
        self.repo.gate("card-three-a", note)
        self.repo.gate("card-three-b", note)
        self.repo.commit("landing r3")
        self.repo.landing("r5", "CARD-FIVE")
        self.repo.landing("side-lane", "CARD-SIDE")
        sentence, problems = self.sentence()
        self.assertTrue(sentence.startswith(
            "Unpublished landings (user decision 2026-11-16): the newest committed landing "
            f"baseline record is `{first[:9]}` (demo and other, "
            "[record](reports/landing-one/README.md)); no later landing has one, so 4 landings "
            "completed steps 1–7 of `scripts/land.py` (records, full landing gate, merge) but not "
            "step 8: integrate/r2 (CARD-TWO) to r5 (CARD-FIVE) and integrate/side-lane "
            "(CARD-SIDE); r4 has no unpublished landing gate record. "), sentence)
        self.assertTrue(sentence.endswith(f"(`land.py publish --previous {first[:9]}`)."))
        self.assertEqual(problems, ["docs/reports/card-side/integration/gate.json: "
                                    "integrate/side-lane has no rN number"])
        lines = ul.listing(self.root, self.git)
        self.assertIn("integrate/r1: published: CARD-ONE "
                      "[docs/reports/card-one/integration/gate.json]", lines)
        self.assertIn("integrate/r3: unpublished: CARD-THREE-A and CARD-THREE-B "
                      "[docs/reports/card-three-a/integration/gate.json, "
                      "docs/reports/card-three-b/integration/gate.json]", lines)
        self.assertIn("4 of 5 landings unpublished", lines)

    def test_a_publication_that_moved_no_baseline_is_read_from_the_ledger(self):
        self.repo.landing("r1", "CARD-ONE")
        second = self.repo.landing("r2", "CARD-TWO")
        self.repo.publication(second)
        self.repo.commit("record r2's publication")
        sentence, _ = self.sentence()
        self.assertIn(f"`{second[:9]}` (no baseline moved, "
                      "[record](development/landing-publications.json)); every landing gate "
                      "record", sentence)
        self.assertIn("no landing is unpublished", sentence)
        third = self.repo.landing("r3", "CARD-THREE")
        sentence, _ = self.sentence()
        self.assertIn("so 1 landing completed steps 1–7", sentence)
        self.assertIn("not step 8: integrate/r3 (CARD-THREE).", sentence)
        self.assertNotEqual(third, second)

    def test_a_record_without_a_merges_clause_is_named_by_its_directory(self):
        self.repo.gate("windows-ci-fix", "Landing integrate/r7 (merges fix/windows 8231af235).")
        self.repo.commit("landing r7")
        sentence, problems = self.sentence()
        self.assertIn("integrate/r7 (WINDOWS-CI-FIX)", sentence)
        self.assertIn("named by its directory WINDOWS-CI-FIX", problems[0])

    def test_archived_landing_gate_records_preserve_publication_and_directory_fallback(self):
        first = self.repo.landing("r1", "CARD-ONE")
        self.repo.publication(first)
        self.repo.commit("publish r1 before archiving")
        archived = self.root / "docs/reports/archive/wave-48/card-one"
        archived.parent.mkdir(parents=True, exist_ok=True)
        git(self.root, "mv", "docs/reports/card-one", "docs/reports/archive/wave-48/card-one")
        self.repo.gate("archive/wave-48/legacy-fix",
                       "Landing integrate/r2 (merges fix/legacy 8231af235).")
        self.repo.commit("archive card-one and add archived r2")
        sentence, problems = self.sentence()
        self.assertIn("1 landing completed steps 1–7", sentence)
        self.assertIn("integrate/r2 (LEGACY-FIX)", sentence)
        self.assertIn("named by its directory LEGACY-FIX", problems[0])

    def test_untracked_records_count_only_in_production_mode(self):
        self.repo.gate("card-new", "Landing integrate/r9 (merges CARD-NEW 1234567).")
        self.assertIn("none", self.sentence()[0])
        _, new, _ = ul.generated_status(self.root, ul.Git(self.root))
        self.assertIn("integrate/r9 (CARD-NEW)", new)

    def test_a_published_revision_outside_the_object_store_is_an_error(self):
        self.repo.landing("r1", "CARD-ONE")
        self.repo.publication("f" * 40)
        with self.assertRaisesRegex(ul.LandingError, "object store"):
            ul.generated_status(self.root, self.git)

    def test_malformed_records_are_errors(self):
        self.repo.landing("r1", "CARD-ONE")
        (self.root / ul.PUBLICATIONS).parent.mkdir(parents=True, exist_ok=True)
        (self.root / ul.PUBLICATIONS).write_text(json.dumps({"publications": []}))
        with self.assertRaisesRegex(ul.LandingError, "quirin-landing-publications/1"):
            ul.generated_status(self.root, self.git)

    def test_the_markers_must_be_present_once(self):
        for text in ("# Status\n", STATUS + STATUS):
            (self.root / ul.STATUS).write_text(text)
            with self.assertRaisesRegex(ul.LandingError, "exactly one"):
                ul.generated_status(self.root, self.git)

    def test_regeneration_rewrites_only_the_block(self):
        old, new, _ = ul.generated_status(self.root, self.git)
        self.assertEqual(old, STATUS)
        self.assertTrue(new.startswith("# Current status\n\n### Unpublished landings\n\n"
                                       + ul.START_LINE + "\n"))
        self.assertTrue(new.endswith(ul.END + "\n\n## Next\n\nKept.\n"))
        self.assertEqual(ul.regenerate(new, self.sentence()[0]), new)


class ChainBreak(unittest.TestCase):
    """Card LIVE-ROUTES-REBASELINE: a closed old chain, the landings between
    the chains and the new chain's own publications."""

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.repo = Repository(self.directory.name)
        self.root = self.repo.root
        self.git = ul.Git(self.root, untracked=False)
        self.old = self.repo.landing("r1", "CARD-ONE")
        self.repo.baseline_history("demo", self.old, "docs/reports/landing-one/README.md")
        self.repo.commit("record r1's baseline")
        self.repo.landing("r2", "CARD-TWO")
        self.repo.landing("r3", "CARD-THREE")
        self.repo.chain_break(git(self.root, "rev-parse", self.old))
        self.repo.commit("break the chain")

    def tearDown(self):
        self.directory.cleanup()

    def sentence(self):
        _, new, _ = ul.generated_status(self.root, self.git)
        start, end = ul.block_bounds(new)
        return new[start:end].split("\n")[1]

    def test_before_the_new_chain_every_later_landing_has_no_publication(self):
        sentence = self.sentence()
        self.assertTrue(sentence.startswith(
            "Landing chains (user decision 2026-12-03): the old landing-baseline chain ends at "
            f"`{self.old[:9]}` (demo, [record](reports/landing-one/README.md)), published on "
            "the original host; the new chain starts at the first `land.py publish "
            "--bootstrap` on the landing host, which has not run yet. 2 landings since the old "
            "chain completed steps 1–7"), sentence)
        self.assertIn("but have no publication: integrate/r2 (CARD-TWO) to r3 (CARD-THREE). "
                      "The new chain's first publication publishes only the landing it "
                      "measures", sentence)
        self.assertIn(ul.CHAIN_DECISION, sentence)
        self.assertNotIn("--previous", sentence)
        lines = ul.listing(self.root, self.git)
        self.assertIn("integrate/r1: published: CARD-ONE "
                      "[docs/reports/card-one/integration/gate.json]", lines)
        self.assertIn("integrate/r2: never published (between chains): CARD-TWO "
                      "[docs/reports/card-two/integration/gate.json]", lines)
        self.assertIn("2 of 3 landings between the chains, never published", lines)

    def test_the_bootstrap_publication_starts_the_new_chain(self):
        start = self.repo.landing("r4", "CARD-FOUR")
        self.repo.publication(start, bootstrap=True)
        self.repo.commit("publish r4")
        sentence = self.sentence()
        self.assertIn(f"the new chain starts at `{start[:9]}` (no baseline moved, "
                      "[record](development/landing-publications.json)), its first bootstrap "
                      "publication on the landing host. 2 landings between the two chains "
                      "completed steps 1–7 of `scripts/land.py` (records, full landing gate, "
                      "merge) but were never published: integrate/r2 (CARD-TWO) to r3 "
                      "(CARD-THREE). Every landing of the new chain is in a published landing. ",
                      sentence)
        self.repo.landing("r5", "CARD-FIVE")
        sentence = self.sentence()
        self.assertIn(f"In the new chain, the newest publication is `{start[:9]}`, and 1 "
                      "landing awaits step 8: integrate/r5 (CARD-FIVE). ", sentence)
        lines = ul.listing(self.root, self.git)
        self.assertIn("integrate/r4: published: CARD-FOUR "
                      "[docs/reports/card-four/integration/gate.json]", lines)
        self.assertIn("integrate/r5: unpublished: CARD-FIVE "
                      "[docs/reports/card-five/integration/gate.json]", lines)

    def test_a_malformed_or_unrecorded_chain_break_is_an_error(self):
        self.repo.chain_break("f" * 40)
        with self.assertRaisesRegex(ul.LandingError, "not a recorded publication"):
            ul.generated_status(self.root, self.git)
        self.repo.chain_break("abc")
        with self.assertRaisesRegex(ul.LandingError, "chain_break must be"):
            ul.generated_status(self.root, self.git)


class StructuredLanding(unittest.TestCase):
    """Card LANDING-GATE-RECORD-UNSTRUCTURED: structured `landing` objects on
    landing gate records, precedence over free-text `note`, fail-closed
    validation, and backward compatibility with historical records."""

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.repo = Repository(self.directory.name)
        self.root = self.repo.root
        self.git = ul.Git(self.root, untracked=False)

    def tearDown(self):
        self.directory.cleanup()

    def sentence(self):
        _, new, problems = ul.generated_status(self.root, self.git)
        start, end = ul.block_bounds(new)
        return new[start:end].split("\n")[1], problems

    def test_emission_and_round_trip_parsing(self):
        landing = ul.build_landing(
            label="r60",
            merges=[
                {"card": "CARD-ALPHA", "revision": "abcdef0"},
                {"card": "CARD-BETA phase 2", "revision": "1234567890abcdef"},
            ],
            base="0123456",
            merge_revision="fedcba9",
        )
        path_a = self.root / "docs/reports/card-alpha/integration/gate.json"
        path_b = self.root / "docs/reports/card-beta/integration/gate.json"
        doc = ul.write_landing_gate(path_a, landing, gate_fields={"standing_gate": "pass"})
        ul.write_landing_gate(path_b, landing, gate_fields={"standing_gate": "pass"})
        self.assertEqual(doc["landing"]["schema"], ul.LANDING_RECORD_SCHEMA)
        self.assertEqual(doc["landing"]["label"], "r60")
        self.assertEqual(doc["landing"]["base"], "0123456")
        self.assertEqual(doc["landing"]["merge_revision"], "fedcba9")
        self.assertIn("Landing integrate/r60 (base main 0123456; merges CARD-ALPHA abcdef0, "
                      "CARD-BETA phase 2 1234567890abcdef).", doc["note"])
        self.repo.commit("structured r60")
        landings, problems = ul.read_landings(self.root, self.git)
        self.assertEqual(problems, [])
        self.assertEqual(len(landings), 1)
        self.assertTrue(landings[0]["structured"])
        self.assertFalse(landings[0]["fallback"])
        self.assertEqual(landings[0]["label"], "r60")
        self.assertEqual(landings[0]["number"], 60)
        self.assertEqual(landings[0]["cards"], ["CARD-ALPHA", "CARD-BETA phase 2"])
        self.assertEqual(landings[0]["merges"], landing["merges"])
        self.assertEqual(len(landings[0]["records"]), 2)
        sentence, sentence_problems = self.sentence()
        self.assertEqual(sentence_problems, [])
        self.assertIn("integrate/r60 (CARD-ALPHA and CARD-BETA phase 2)", sentence)

    def test_same_label_with_distinct_merges_stays_distinct(self):
        first = ul.build_landing("r15", [{"card": "LANE-A", "revision": "1111111"}])
        second = ul.build_landing("r15", [{"card": "LANE-B", "revision": "2222222"}])
        ul.write_landing_gate(self.root / "docs/reports/lane-a/integration/gate.json", first)
        ul.write_landing_gate(self.root / "docs/reports/lane-b/integration/gate.json", second)
        self.repo.commit("two r15s")
        landings, problems = ul.read_landings(self.root, self.git)
        self.assertEqual(problems, [])
        self.assertEqual([g["cards"] for g in landings], [["LANE-A"], ["LANE-B"]])

    def test_structured_landing_takes_precedence_over_free_text_note(self):
        # 1. Conflicting free-text note is ignored in favor of structured `landing`.
        self.repo.gate(
            "card-real",
            "Landing integrate/r999 (base main 0000000; merges WRONG-CARD 0000000).",
            landing={"label": "r12", "merges": [{"card": "REAL-CARD", "revision": "abcdef0"}]},
        )
        # 2. Missing `note` altogether still parses via structured `landing`.
        self.repo.gate(
            "card-noteless",
            None,
            landing={"label": "r13", "merges": [{"card": "NOTELESS-CARD", "revision": "1234567"}]},
        )
        # 3. Non-matching branch-merge note does not fall back to directory name.
        self.repo.gate(
            "wrong-dir-name",
            "Landing integrate/r14 (merges fix/some-branch 8231af235).",
            landing={"label": "r14", "merges": [{"card": "STRUCTURED-FIX", "revision": "8231af235"}]},
        )
        self.repo.commit("structured precedence")
        landings, problems = ul.read_landings(self.root, self.git)
        self.assertEqual(problems, [])
        self.assertEqual([(g["label"], g["cards"]) for g in landings], [
            ("r12", ["REAL-CARD"]),
            ("r13", ["NOTELESS-CARD"]),
            ("r14", ["STRUCTURED-FIX"]),
        ])
        sentence, _ = self.sentence()
        self.assertIn("integrate/r12 (REAL-CARD) to r14 (STRUCTURED-FIX)", sentence)
        self.assertNotIn("WRONG-CARD", sentence)
        self.assertNotIn("r999", sentence)
        self.assertNotIn("WRONG-DIR-NAME", sentence)

    def test_mixed_historical_and_structured_records(self):
        self.repo.landing("r1", "HISTORICAL-ONE")
        self.repo.gate(
            "structured-two",
            "Landing integrate/r2 (merges STRUCTURED-TWO abcdef0).",
            landing={"label": "r2", "merges": [{"card": "STRUCTURED-TWO", "revision": "abcdef0"}]},
        )
        self.repo.commit("structured r2")
        landings, problems = ul.read_landings(self.root, self.git)
        self.assertEqual(problems, [])
        self.assertEqual([(g["label"], g["cards"], g["structured"]) for g in landings], [
            ("r1", ["HISTORICAL-ONE"], False),
            ("r2", ["STRUCTURED-TWO"], True),
        ])

    def test_malformed_structured_landing_is_refused_fail_closed(self):
        bad_cases = [
            ("null landing", None),
            ("bool landing without gate-scope schema", True),
            ("list landing", []),
            ("string landing", "r1"),
            ("missing label", {"merges": [{"card": "CARD-A", "revision": "abcdef0"}]}),
            ("empty label", {"label": "", "merges": [{"card": "CARD-A", "revision": "abcdef0"}]}),
            ("label with slash", {"label": "integrate/r1",
                                  "merges": [{"card": "CARD-A", "revision": "abcdef0"}]}),
            ("non-string label", {"label": 1, "merges": [{"card": "CARD-A", "revision": "abcdef0"}]}),
            ("missing merges", {"label": "r1"}),
            ("non-list merges", {"label": "r1", "merges": {"card": "CARD-A", "revision": "abcdef0"}}),
            ("empty merges", {"label": "r1", "merges": []}),
            ("non-dict merge entry", {"label": "r1", "merges": ["CARD-A abcdef0"]}),
            ("missing card", {"label": "r1", "merges": [{"revision": "abcdef0"}]}),
            ("missing revision", {"label": "r1", "merges": [{"card": "CARD-A"}]}),
            ("unknown merge key", {"label": "r1",
                                   "merges": [{"card": "CARD-A", "revision": "abcdef0", "extra": 1}]}),
            ("empty card", {"label": "r1", "merges": [{"card": "   ", "revision": "abcdef0"}]}),
            ("untrimmed card", {"label": "r1", "merges": [{"card": " CARD-A", "revision": "abcdef0"}]}),
            ("multiline card", {"label": "r1", "merges": [{"card": "CARD-A\nB", "revision": "abcdef0"}]}),
            ("short revision", {"label": "r1", "merges": [{"card": "CARD-A", "revision": "abc12"}]}),
            ("uppercase revision", {"label": "r1", "merges": [{"card": "CARD-A", "revision": "ABCDEF0"}]}),
            ("non-hex revision", {"label": "r1", "merges": [{"card": "CARD-A", "revision": "zzzzzzz"}]}),
            ("overlong revision", {"label": "r1", "merges": [{"card": "CARD-A", "revision": "a" * 41}]}),
            ("wrong schema", {"schema": "wrong/1", "label": "r1",
                              "merges": [{"card": "CARD-A", "revision": "abcdef0"}]}),
            ("unknown top-level key", {"label": "r1",
                                       "merges": [{"card": "CARD-A", "revision": "abcdef0"}],
                                       "unexpected": True}),
            ("bad base revision", {"label": "r1",
                                   "merges": [{"card": "CARD-A", "revision": "abcdef0"}],
                                   "base": "not-a-sha"}),
            ("null merge_revision", {"label": "r1",
                                     "merges": [{"card": "CARD-A", "revision": "abcdef0"}],
                                     "merge_revision": None}),
        ]
        for name, bad_landing in bad_cases:
            with self.subTest(name):
                path = self.root / "docs/reports/bad-card/integration/gate.json"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps({
                    "note": "Landing integrate/r1 (merges CARD-A abcdef0).",
                    "landing": bad_landing,
                }))
                self.repo.commit(f"bad {name}")
                with self.assertRaises(ul.LandingError):
                    ul.read_landings(self.root, self.git)

    def test_gate_scope_boolean_landing_flag_is_ignored_not_rejected(self):
        self.repo.gate(
            "raw-scope-log",
            "Integrator landing gate on 2c07390b6",
            landing=True,
            extra={"schema": "quirin-gate-scope/1"},
        )
        self.repo.commit("raw gate-scope log")
        landings, problems = ul.read_landings(self.root, self.git)
        self.assertEqual(landings, [])
        self.assertEqual(problems, [])


class RealRepository(unittest.TestCase):
    def test_the_committed_sentence_equals_the_generated_one(self):
        old, new, _ = ul.generated_status(ROOT, ul.Git(ROOT, untracked=False))
        self.assertEqual(old, new, f"run {ul.WRITE_COMMAND}")


if __name__ == "__main__":
    unittest.main()
