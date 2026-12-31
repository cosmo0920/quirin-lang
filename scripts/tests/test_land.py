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

"""Card RECORDS-TOOLING: `scripts/land.py` prints the post-gate landing
sequence and refuses a stale matrix count or report index before the Python
suite reruns. Card STATUS-REGROWTH-BY-PREPEND: it also refuses a STATUS page
over 32 KiB and a stale unpublished-landings sentence, which `land.py
unpublished --write` regenerates, and `publish` records each publication."""
import contextlib
import gzip
import hashlib
import io
import json
import shutil
import subprocess
import sys
import tempfile
import types
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import land  # noqa: E402


FIGURES = {"rows": 2, "row_statuses": {"Safe": 1, "Unknown": 1}, "row_verdicts_sha256": "a" * 64}
PROFILE_ROUTES = (("corpus", "eight-home"), ("system", "fluent-bit-system"),
                  ("slice", "fluent-bit-tail-pause"))


def comparison(before=FIGURES, after=FIGURES, routes=PROFILE_ROUTES):
    """A `quirin-native-comparison/1` record's prev -> tip slots that land.py reads."""
    return {"routes": [{"name": name, "profile": profile} for name, profile in routes],
            "comparisons": [{"before": "prev", "after": "tip", "routes": {
                name: {"figures": {"before": before, "after": after}}
                for name, _ in routes}}]}


class FakeProfiles:
    """The evaluation_profiles API land.py applies, with scripted answers."""
    ProfileError = type("ProfileError", (Exception,), {})

    def __init__(self, live=("eight-home", "fluent-bit-system", "fluent-bit-tail-pause"),
                 frozen=(), moved=(), history_error=None, baseline_moved_since_prior=()):
        self.live, self.frozen, self.moved = live, frozen, moved
        self.history_error = history_error
        self.baseline_moved = baseline_moved_since_prior
        self.compared = []

    def load_profiles(self, root):
        records = {name: {"policy": {"kind": "live"}} for name in self.live}
        records.update({name: {"policy": {"kind": "frozen"}} for name in self.frozen})
        return records

    def compare(self, root, name, figures):
        self.compared.append(name)
        if name in self.frozen:
            return 2, [f"{name} is frozen"]
        if name in self.moved:
            return 1, [f"rows: baseline 2, run {figures['rows']}"]
        return 0, []

    def check_history(self, root):
        if self.history_error:
            raise self.ProfileError(self.history_error)
        return 0

    def _record_at(self, root, revision, name):
        return {"baseline": {"sha256": "old" if name in self.baseline_moved else "same"}}

    def _load_profile(self, root, name):
        return {"baseline": {"sha256": "same"}}


def run(*argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        code = land.main(list(argv))
    return code, out.getvalue(), err.getvalue()


class Land(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        (self.root / "scripts").mkdir()
        shutil.copy(ROOT / "scripts/build_docs_index.py", self.root / "scripts")
        (self.root / "docs/reports/card").mkdir(parents=True)
        (self.root / "docs/reports/card/README.md").write_text("# Card\n")
        subprocess.run([sys.executable, "-I", str(self.root / "scripts/build_docs_index.py")],
                       check=True, capture_output=True)
        self.matrix = {"dimensions": {"requirements": 1, "named_followups": 2},
                       "requirements": [{}], "named_followups": [{"id": "A"}, {"id": "B"}]}
        self.write_matrix()
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        (self.root / land.STATUS).write_text(
            "# Status\n\n<!-- unpublished-landings: x -->\nold\n"
            "<!-- unpublished-landings:end -->\n")
        self.assertEqual(run("unpublished", "--write", "--root", str(self.root))[0], 0)

    def tearDown(self):
        self.directory.cleanup()

    def write_matrix(self):
        path = self.root / land.MATRIX
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(self.matrix))

    def test_the_sequence_regenerates_before_the_python_suite(self):
        code, out, _ = run()
        self.assertEqual(code, 0)
        lines = out.splitlines()
        self.assertEqual(len(lines), len(land.SEQUENCE))
        position = {step: index for index, step in enumerate(land.SEQUENCE)}
        python = position["python3 -m unittest discover -s scripts/tests"]
        self.assertLess(position[land.MATRIX_COMMAND], python)
        self.assertLess(position[land.INDEX_COMMAND], python)
        self.assertLess(position[land.CONTRIBUTIONS_COMMAND], position["python3 scripts/land.py check"])
        self.assertLess(position[land.UNPUBLISHED_COMMAND], position["python3 scripts/land.py check"])
        self.assertIn(land.UNPUBLISHED_COMMAND, land.SEQUENCE[-1])
        self.assertLess(position["python3 scripts/land.py check"], python)
        self.assertLess(python, position[land.SEQUENCE[-1]])

    def test_publication_requires_a_previous_baseline_unless_bootstrapping(self):
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        subprocess.run(["git", "-C", str(self.root), "-c", "user.name=Test",
                        "-c", "user.email=test@example.invalid", "commit", "-qm",
                        "initial", "--allow-empty"], check=True)
        release = self.root / "target/release"
        release.mkdir(parents=True)
        (release / "quirin-audit").touch()
        (release / "quirin-audit-measure").touch()
        inputs = self.root / "inputs"
        inputs.mkdir()
        subprocess.run(["git", "-C", str(self.root), "add", "-A"], check=True)
        subprocess.run(["git", "-C", str(self.root), "-c", "user.name=Test",
                        "-c", "user.email=test@example.invalid", "commit", "-qm",
                        "landing"], check=True)
        with self.assertRaisesRegex(ValueError, "previous baseline is absent"):
            land.publish(self.root, inputs_base=inputs)

    def test_first_publication_then_verified_baseline_side(self):
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        (self.root / ".gitignore").write_text("private/\n")
        release = self.root / "target/release"
        release.mkdir(parents=True)
        host = release / "quirin-audit"
        host.write_text("""#!/usr/bin/env python3
import json, pathlib, sys
args = sys.argv[1:]
root = pathlib.Path.cwd()
log = root / 'private/calls.jsonl'
log.parent.mkdir(parents=True, exist_ok=True)
with log.open('a') as stream:
    stream.write(json.dumps(args) + '\\n')
out = pathlib.Path(args[args.index('--output') + 1])
if 'publish' in args:
    for profile in ('eight-home', 'fluent-bit-system', 'fluent-bit-tail-pause'):
        (out / profile).mkdir(parents=True)
else:
    (out / 'sides/tip').mkdir(parents=True)
    (out / 'native-comparison.json').write_text(
        (root / 'comparison.json').read_text())
""")
        (self.root / ".gitignore").write_text("private/\ncomparison.json\n")
        (self.root / "comparison.json").write_text(json.dumps(comparison()))
        host.chmod(0o755)
        (release / "quirin-audit-measure").touch()
        inputs = self.root / "inputs"
        inputs.mkdir()
        def commit(message):
            subprocess.run(["git", "-C", str(self.root), "add", "-A"], check=True)
            subprocess.run(["git", "-C", str(self.root), "-c", "user.name=Test",
                            "-c", "user.email=test@example.invalid", "commit", "-qm",
                            message, "--allow-empty"], check=True)
            return land.git_revision(self.root, "HEAD")
        first = commit("first")
        second = commit("landing one")
        fake = FakeProfiles()
        with mock.patch.object(land, "evaluation_profiles", fake):
            land.publish(self.root, inputs_base=inputs, bootstrap=True)
            third = commit("landing two")
            land.publish(self.root, inputs_base=inputs)
        self.assertEqual(sorted(fake.compared), sorted(2 * [p for _, p in PROFILE_ROUTES]))
        calls = [json.loads(line) for line in (self.root / "private/calls.jsonl").read_text().splitlines()]
        self.assertIn(f"prev=rev:{first}", calls[0])
        self.assertIn(f"tip=rev:{second}", calls[0])
        self.assertIn(f"prev=baseline:{second}", calls[2])
        self.assertIn(f"tip=rev:{third}", calls[2])
        ledger = json.loads((self.root / "docs/development/landing-publications.json").read_text())
        self.assertEqual(ledger["schema"], "quirin-landing-publications/1")
        self.assertEqual([(entry["revision"], entry["previous"])
                          for entry in ledger["publications"]], [(second, first), (third, second)])

    def stub_landing(self, record):
        """A two-commit repository whose stub host writes `record`; returns the inputs."""
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        (self.root / ".gitignore").write_text("private/\n")
        release = self.root / "target/release"
        release.mkdir(parents=True)
        host = release / "quirin-audit"
        host.write_text("#!" + sys.executable + "\n" + f"""import json, pathlib, sys
args = sys.argv[1:]
log = pathlib.Path.cwd() / 'private/calls.jsonl'
log.parent.mkdir(parents=True, exist_ok=True)
with log.open('a') as stream:
    stream.write(json.dumps(args) + '\\n')
out = pathlib.Path(args[args.index('--output') + 1])
if 'publish' in args:
    (out / 'eight-home').mkdir(parents=True)
else:
    (out / 'sides/tip').mkdir(parents=True)
    (out / 'native-comparison.json').write_text({json.dumps(json.dumps(record))})
""")
        host.chmod(0o755)
        (release / "quirin-audit-measure").touch()
        inputs = self.root / "inputs"
        inputs.mkdir()
        for message in ("first", "landing"):
            subprocess.run(["git", "-C", str(self.root), "add", "-A"], check=True)
            subprocess.run(["git", "-C", str(self.root), "-c", "user.name=Test",
                            "-c", "user.email=test@example.invalid", "commit", "-qm",
                            message, "--allow-empty"], check=True)
        return inputs

    def test_moved_live_figures_refuse_publication_and_keep_the_measurement(self):
        inputs = self.stub_landing(comparison(after=dict(FIGURES, rows=3)))
        # Every route's figures moved; the other two landed their new baselines.
        fake = FakeProfiles(moved=("eight-home",), baseline_moved_since_prior=(
            "fluent-bit-system", "fluent-bit-tail-pause"))
        with mock.patch.object(land, "evaluation_profiles", fake):
            with self.assertRaisesRegex(ValueError, "the landing does not complete") as caught:
                land.publish(self.root, inputs_base=inputs, bootstrap=True)
        message = str(caught.exception)
        self.assertIn("eight-home: the landed figures moved", message)
        self.assertIn("baseline_history", message)
        self.assertIn("rows: baseline 2, run 3", message)
        self.assertNotIn("fluent-bit-system", message)
        self.assertFalse((self.root / "private/baselines").exists(), "nothing published")
        calls = (self.root / "private/calls.jsonl").read_text().splitlines()
        self.assertEqual(len(calls), 1, "measured once, never published")
        self.assertEqual(len(list((self.root / "private/measure").iterdir())), 1)

    def test_the_policy_refuses_each_unproven_case(self):
        refuse = land.profile_policy
        self.assertEqual(refuse(self.root, comparison(), "p", FakeProfiles()), [])
        # A live profile no route measured.
        found = refuse(self.root, comparison(routes=PROFILE_ROUTES[:2]), "p", FakeProfiles())
        self.assertEqual(found, ["fluent-bit-tail-pause: live profile not measured"])
        # A side without figures.
        found = refuse(self.root, comparison(after=None), "p", FakeProfiles())
        self.assertEqual(len(found), 3)
        self.assertTrue(all("no figures on both sides" in line for line in found))
        # A frozen profile measured as live: its results never move.
        found = refuse(self.root, comparison(), "p",
                       FakeProfiles(live=("eight-home", "fluent-bit-system"),
                                    frozen=("fluent-bit-tail-pause",)))
        self.assertEqual(found, ["fluent-bit-tail-pause: fluent-bit-tail-pause is frozen"])
        # The history policy (append-only history, frozen never moves) fails.
        found = refuse(self.root, comparison(), "p", FakeProfiles(history_error="rewritten"))
        self.assertEqual(found, ["profile history policy: rewritten"])
        # No prev -> tip comparison at all.
        self.assertEqual(refuse(self.root, {"comparisons": []}, "p", FakeProfiles()),
                         ["the measurement has no single prev -> tip comparison"])
        # The figures moved since the previous landing: the committed baseline must
        # have moved in that range too.
        moved = comparison(before=dict(FIGURES, rows=1))
        found = refuse(self.root, moved, "p", FakeProfiles())
        self.assertEqual(len(found), 3)
        self.assertIn("the figures moved since p but the committed baseline did not", found[0])
        self.assertEqual(refuse(self.root, moved, "p", FakeProfiles(
            baseline_moved_since_prior=[name for _, name in PROFILE_ROUTES])), [])

    def test_the_policy_reads_the_committed_baselines(self):
        """The real evaluation_profiles API on this tree: the committed live
        baselines' own figures pass; one moved figure refuses."""
        profiles = land.evaluation_profiles.load_profiles(ROOT)
        live = {name: record for name, record in profiles.items()
                if record["policy"]["kind"] == "live"}
        figures = {name: json.loads((ROOT / record["baseline"]["path"]).read_text())["figures"]
                   for name, record in live.items()}
        routes = tuple((f"route-{name}", name) for name in sorted(live))

        def record(changed=None):
            document = comparison(routes=routes)
            for route, name in routes:
                after = dict(figures[name], **(changed or {}).get(name, {}))
                document["comparisons"][0]["routes"][route]["figures"] = {
                    "before": after, "after": after}
            return document

        self.assertEqual(land.profile_policy(ROOT, record(), "HEAD"), [])
        name = sorted(live)[0]
        found = land.profile_policy(ROOT, record({name: {"rows": -1}}), "HEAD")
        self.assertEqual(len(found), 1)
        self.assertTrue(found[0].startswith(f"{name}: the landed figures moved"), found)
        self.assertIn("rows: baseline", found[0])

    def test_fresh_records_pass(self):
        code, out, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 0, err)
        self.assertIn("fresh", out)

    def test_a_stale_named_followups_count_is_refused_with_the_command(self):
        self.matrix["named_followups"].append({"id": "C"})
        self.write_matrix()
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 1)
        self.assertIn("dimensions.named_followups is 2 against 3 entries", err)
        self.assertIn(land.MATRIX_COMMAND, err)

    def test_a_stale_report_index_is_refused(self):
        (self.root / "docs/reports/new-card").mkdir()
        (self.root / "docs/reports/new-card/README.md").write_text("# New\n")
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 1)
        self.assertIn(land.INDEX_COMMAND, err)

    def test_a_stale_contributions_page_is_refused(self):
        """Card CONTRIBUTION-LEDGERS: the page is checked when the tree has it."""
        shutil.copy(ROOT / "scripts/contribution_ledgers.py", self.root / "scripts")
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 1)
        self.assertIn(land.CONTRIBUTIONS_COMMAND, err)
        subprocess.run([sys.executable, "-I", str(self.root / "scripts/contribution_ledgers.py"),
                        "--root", str(self.root), "render"], check=True, capture_output=True)
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 0, err)

    def test_a_status_page_over_the_bound_is_refused_with_the_compaction_pointer(self):
        path = self.root / land.STATUS
        text = path.read_text()
        path.write_text(text + "x" * (land.STATUS_BYTE_LIMIT - len(text.encode())))
        self.assertEqual(run("check", "--root", str(self.root))[0], 0, "exactly 32 KiB passes")
        path.write_text(path.read_text() + "x")
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 1)
        self.assertIn("docs/STATUS.md is 32,769 bytes, over the 32,768-byte bound", err)
        self.assertIn("docs/agents/operations.md#maintenance-cadence", err)

    def test_a_hand_edited_unpublished_sentence_is_refused_and_regenerated(self):
        path = self.root / land.STATUS
        generated = path.read_text()
        path.write_text(generated.replace("Unpublished landings: none", "Unpublished landings: r9"))
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 1)
        self.assertIn("unpublished-landings sentence differs", err)
        self.assertIn(land.UNPUBLISHED_COMMAND, err)
        code, out, _ = run("unpublished", "--write", "--root", str(self.root))
        self.assertEqual(code, 0)
        self.assertIn("rewrote", out)
        self.assertEqual(path.read_text(), generated)
        self.assertEqual(run("check", "--root", str(self.root))[0], 0)

    def test_a_new_landing_gate_record_makes_the_sentence_stale(self):
        gate = self.root / "docs/reports/card/integration/gate.json"
        gate.parent.mkdir(parents=True)
        gate.write_text(json.dumps({"note": "Landing integrate/r1 (merges CARD 1234567)."}))
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 1)
        self.assertIn(land.UNPUBLISHED_COMMAND, err)
        code, out, _ = run("unpublished", "--write", "--root", str(self.root))
        self.assertEqual(code, 0)
        self.assertIn("integrate/r1: unpublished: CARD", out)
        self.assertIn("integrate/r1 (CARD)", (self.root / land.STATUS).read_text())
        self.assertEqual(run("check", "--root", str(self.root))[0], 0)

    def test_missing_markers_are_refused(self):
        (self.root / land.STATUS).write_text("# Status\n")
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 1)
        self.assertIn("cannot be generated", err)
        self.assertEqual(run("unpublished", "--write", "--root", str(self.root))[0], 1)

    def test_a_publication_is_recorded_once(self):
        land.record_publication(self.root, "a" * 40, "b" * 40, "stamp")
        with self.assertRaisesRegex(ValueError, "already records"):
            land.record_publication(self.root, "a" * 40, "b" * 40, "stamp")
        (self.root / "docs/development/landing-publications.json").write_text("[]")
        with self.assertRaisesRegex(ValueError, "is not a quirin-landing-publications/1"):
            land.record_publication(self.root, "c" * 40, "b" * 40, "stamp")

    def test_a_bootstrap_publication_keeps_the_chain_break(self):
        """Card LIVE-ROUTES-REBASELINE: the entry says it was a bootstrap and
        the ledger's chain_break survives the append."""
        path = self.root / "docs/development/landing-publications.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        chain = {"old_chain_end": "d" * 40, "decision": "user decision 2026-12-03"}
        path.write_text(json.dumps({"schema": "quirin-landing-publications/1",
                                    "chain_break": chain, "publications": []}))
        land.record_publication(self.root, "a" * 40, "b" * 40, "stamp", bootstrap=True)
        land.record_publication(self.root, "c" * 40, "a" * 40, "stamp")
        ledger = json.loads(path.read_text())
        self.assertEqual(ledger["chain_break"], chain)
        self.assertIs(ledger["publications"][0]["bootstrap"], True)
        self.assertNotIn("bootstrap", ledger["publications"][1])

    def test_record_command_emits_structured_landing_and_round_trips(self):
        gate_rel = "docs/reports/card/integration/gate.json"
        code, out, err = run(
            "record",
            "--root", str(self.root),
            "--gate", gate_rel,
            "--label", "r77",
            "--merge", "CARD-ONE=abcdef0",
            "--merge", "CARD-TWO:1234567890",
            "--base", "0123456",
            "--merge-revision", "fedcba9",
        )
        self.assertEqual(code, 0, err)
        self.assertIn("r77", out)
        recorded = json.loads((self.root / gate_rel).read_text(encoding="utf-8"))
        self.assertEqual(recorded["landing"], {
            "schema": "quirin-landing-gate-record/1",
            "label": "r77",
            "merges": [
                {"card": "CARD-ONE", "revision": "abcdef0"},
                {"card": "CARD-TWO", "revision": "1234567890"},
            ],
            "base": "0123456",
            "merge_revision": "fedcba9",
        })
        self.assertIn("Landing integrate/r77", recorded["note"])
        self.assertEqual(run("check", "--root", str(self.root))[0], 1)
        code, out, err = run("unpublished", "--write", "--root", str(self.root))
        self.assertEqual(code, 0, err)
        self.assertIn("integrate/r77: unpublished: CARD-ONE and CARD-TWO", out)
        self.assertIn("integrate/r77 (CARD-ONE and CARD-TWO)",
                      (self.root / land.STATUS).read_text(encoding="utf-8"))
        self.assertEqual(run("check", "--root", str(self.root))[0], 0)

    def test_record_command_preserves_existing_gate_fields_and_note(self):
        gate = self.root / "docs/reports/card/integration/gate.json"
        gate.parent.mkdir(parents=True, exist_ok=True)
        gate.write_text(json.dumps({"workspace_tests": 999, "note": "Custom note."}))
        code, _, err = run(
            "record",
            "--root", str(self.root),
            "--gate", "docs/reports/card/integration/gate.json",
            "--label", "r88",
            "--merge", "CARD-KEEP=abcdef0",
        )
        self.assertEqual(code, 0, err)
        recorded = json.loads(gate.read_text(encoding="utf-8"))
        self.assertEqual(recorded["workspace_tests"], 999)
        self.assertEqual(recorded["note"], "Custom note.")
        self.assertEqual(recorded["landing"]["label"], "r88")
        self.assertEqual(recorded["landing"]["merges"], [{"card": "CARD-KEEP", "revision": "abcdef0"}])

    def test_record_command_refuses_malformed_inputs_without_writing(self):
        gate = self.root / "docs/reports/card/integration/gate.json"
        for argv in (
            ("record", "--root", str(self.root), "--gate", str(gate), "--label", "r1"),
            ("record", "--root", str(self.root), "--gate", str(gate),
             "--label", "integrate/r1", "--merge", "CARD=abcdef0"),
            ("record", "--root", str(self.root), "--gate", str(gate),
             "--label", "r1", "--merge", "BADSPEC"),
            ("record", "--root", str(self.root), "--gate", str(gate),
             "--label", "r1", "--merge", "CARD=nothex"),
            ("record", "--root", str(self.root), "--gate", str(gate),
             "--label", "r1", "--merge", "CARD=abcdef0", "--base", "short"),
        ):
            with self.subTest(argv=argv):
                code, _, err = run(*argv)
                self.assertEqual(code, 1)
                self.assertTrue(err.strip())
                self.assertFalse(gate.exists())

    def test_check_refuses_malformed_structured_landing_in_gate_record(self):
        gate = self.root / "docs/reports/card/integration/gate.json"
        gate.parent.mkdir(parents=True, exist_ok=True)
        gate.write_text(json.dumps({
            "note": "Landing integrate/r1 (merges CARD 1234567).",
            "landing": {"label": "r1", "merges": []},
        }))
        code, _, err = run("check", "--root", str(self.root))
        self.assertEqual(code, 1)
        self.assertIn("cannot be generated", err)
        self.assertIn("landing.merges", err)

    def test_an_unreadable_matrix_is_refused(self):
        (self.root / land.MATRIX).write_text("{")
        self.assertEqual(run("check", "--root", str(self.root))[0], 1)
        self.matrix.pop("dimensions")
        self.write_matrix()
        self.assertEqual(run("check", "--root", str(self.root))[0], 1)


def _write_step_record(path, before_rev, after_rev, routes=PROFILE_ROUTES,
                       before_fig=FIGURES, after_fig=FIGURES, comparison_label="prev->tip"):
    doc = {
        "schema": "quirin-native-comparison/1",
        "status": "complete",
        "routes": [{"name": name, "profile": profile} for name, profile in routes],
        "sides": {
            "prev": {"revision": before_rev},
            "tip": {"revision": after_rev},
        },
        "comparisons": [{
            "comparison": comparison_label,
            "before": "prev",
            "after": "tip",
            "routes": {
                name: {"status": "complete", "figures": {"before": before_fig, "after": after_fig}}
                for name, _ in routes
            },
        }],
    }
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    raw = json.dumps(doc).encode("utf-8")
    path.write_bytes(raw)
    return hashlib.sha256(raw).hexdigest()


def _make_chain(revs, routes=PROFILE_ROUTES, schema="quirin-measure-chain/1",
                status="complete", step_sources=None, route_overrides=None,
                links=None, unattributed_new_safe=None, rows_by_route=None,
                net_delta=None, embedded_figures=None):
    assert len(revs) >= 3
    steps = []
    for idx in range(len(revs) - 1):
        source = (step_sources[idx] if step_sources is not None
                  else {"kind": "record", "path": f"step{idx + 1}.json",
                        "comparison": "prev->tip"})
        steps.append({
            "step": idx + 1,
            "source": source,
            "comparison": "prev->tip",
            "before": {"side": "prev", "revision": revs[idx]},
            "after": {"side": "tip", "revision": revs[idx + 1]},
        })
    if links is None:
        links = [{"between": [i + 1, i + 2], "joined": True, "refused_because": []}
                 for i in range(len(steps) - 1)]
    route_entries = {}
    for route_name, _ in routes:
        entry = {
            "status": "complete",
            "incomplete_because": [],
            "net_status_delta": dict(net_delta) if net_delta is not None else {"Safe": 0, "Unknown": 0},
            "counts": {},
            "rekeyed": [],
            "rows": list((rows_by_route or {}).get(route_name, [])),
        }
        if embedded_figures is not None:
            entry["figures"] = embedded_figures
        if route_overrides and route_name in route_overrides:
            entry.update(route_overrides[route_name])
        route_entries[route_name] = entry
    return {
        "schema": schema,
        "status": status,
        "steps": steps,
        "links": links,
        "segments": [{
            "steps": [s["step"] for s in steps],
            "points": [{"side": "prev" if i == 0 else "tip", "revision": rev}
                       for i, rev in enumerate(revs)],
            "routes": route_entries,
        }],
        "unattributed_moves": [],
        "unattributed_new_safe": [] if unattributed_new_safe is None else unattributed_new_safe,
    }


class ChainPublication(unittest.TestCase):
    """Card CONNECT-PUBLICATION-CONSUMES-CHAINS: `land.py publish` consumes
    joined `quirin-measure-chain/1` (and `/2`) records and refuses refused,
    incomplete, unattributed-new-Safe, or mismatched-tip chains fail-closed."""

    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.root = Path(self.directory.name)
        subprocess.run(["git", "init", "-q", str(self.root)], check=True)
        (self.root / ".gitignore").write_text("private/\n")
        release = self.root / "target/release"
        release.mkdir(parents=True)
        host = release / "quirin-audit"
        host.write_text("#!" + sys.executable + "\n" + """import json, pathlib, sys
args = sys.argv[1:]
root = pathlib.Path.cwd()
log = root / 'private/calls.jsonl'
log.parent.mkdir(parents=True, exist_ok=True)
with log.open('a') as stream:
    stream.write(json.dumps(args) + '\\n')
out = pathlib.Path(args[args.index('--output') + 1])
if 'publish' in args:
    out.mkdir(parents=True, exist_ok=True)
    (out / 'published.marker').write_text('ok\\n')
""")
        host.chmod(0o755)
        (release / "quirin-audit-measure").touch()
        self.revs = [self._commit(msg) for msg in ("r0", "r1", "r2", "r3")]

    def tearDown(self):
        self.directory.cleanup()

    def _commit(self, message):
        subprocess.run(["git", "-C", str(self.root), "add", "-A"], check=True)
        subprocess.run(["git", "-C", str(self.root), "-c", "user.name=Test",
                        "-c", "user.email=test@example.invalid", "commit", "-qm",
                        message, "--allow-empty"], check=True)
        return land.git_revision(self.root, "HEAD")

    def _write_chain_fixture(self, dirname, revs, routes=PROFILE_ROUTES,
                             schema="quirin-measure-chain/1", gz=False,
                             before_fig=FIGURES, after_fig=FIGURES, **chain_kwargs):
        base_dir = self.root / "private/chains" / dirname
        step1_path = base_dir / "step1/native-comparison.json"
        step2_path = base_dir / "step2/native-comparison.json"
        sha1 = _write_step_record(step1_path, revs[0], revs[1], routes=routes,
                                  before_fig=before_fig, after_fig=before_fig)
        sha2 = _write_step_record(step2_path, revs[1], revs[2], routes=routes,
                                  before_fig=before_fig, after_fig=after_fig)
        tip_side = step2_path.parent / "sides/tip"
        tip_side.mkdir(parents=True, exist_ok=True)
        sources = [
            {"kind": "record", "path": str(step1_path), "sha256": sha1, "comparison": "prev->tip"},
            {"kind": "record", "path": str(step2_path), "sha256": sha2, "comparison": "prev->tip"},
        ]
        doc = _make_chain(revs, routes=routes, schema=schema, step_sources=sources, **chain_kwargs)
        chain_path = base_dir / ("chain.json.gz" if gz else "chain.json")
        if gz:
            with gzip.open(chain_path, "wb") as stream:
                stream.write(json.dumps(doc).encode("utf-8"))
        else:
            chain_path.write_text(json.dumps(doc), encoding="utf-8")
        return chain_path, tip_side, doc

    def test_publish_accepts_joined_chain_v1_and_v2_gz(self):
        for schema, gz in (("quirin-measure-chain/1", False),
                           ("quirin-measure-chain/2", True)):
            with self.subTest(schema=schema, gz=gz):
                # Fresh tip commit per subtest so baseline & ledger don't collide.
                tip = self._commit(f"tip-{schema}")
                revs = [self.revs[1], self.revs[2], tip]
                chain_path, tip_side, _ = self._write_chain_fixture(
                    f"clean-{gz}", revs, schema=schema, gz=gz)
                fake = FakeProfiles()
                with mock.patch.object(land, "evaluation_profiles", fake):
                    code, out, err = run("publish", "--root", str(self.root),
                                         "--chain", str(chain_path))
                self.assertEqual(code, 0, err)
                self.assertIn(tip, out)
                self.assertTrue((self.root / "private/baselines" / tip / "published.marker").is_file())
                calls = [json.loads(line)
                         for line in (self.root / "private/calls.jsonl").read_text().splitlines()]
                self.assertIn("publish", calls[-1])
                self.assertIn(str(tip_side.resolve()), calls[-1])
                ledger = json.loads(
                    (self.root / "docs/development/landing-publications.json").read_text())
                entry = ledger["publications"][-1]
                self.assertEqual(entry["revision"], tip)
                self.assertEqual(entry["previous"], revs[0])
                self.assertEqual(len(entry["chains"]), 1)
                self.assertEqual(entry["chains"][0]["schema"], schema)
                self.assertEqual(entry["chains"][0]["routes"], ["corpus", "slice", "system"])

    def test_publish_joins_multiple_chains_measured_at_different_baselines(self):
        r0, r1, r2, r3 = self.revs
        chain_a, tip_side, _ = self._write_chain_fixture(
            "route-a", [r0, r2, r3], routes=(("corpus", "eight-home"),))
        chain_b, _, _ = self._write_chain_fixture(
            "route-b", [r1, r2, r3],
            routes=(("system", "fluent-bit-system"), ("slice", "fluent-bit-tail-pause")))
        fake = FakeProfiles()
        with mock.patch.object(land, "evaluation_profiles", fake):
            baseline = land.publish(self.root, chains=[chain_a, chain_b], tip_side=tip_side)
        self.assertEqual(baseline, self.root / "private/baselines" / r3)
        self.assertEqual(sorted(fake.compared),
                         sorted(["eight-home", "fluent-bit-system", "fluent-bit-tail-pause"]))
        ledger = json.loads((self.root / "docs/development/landing-publications.json").read_text())
        self.assertEqual(len(ledger["publications"]), 1)
        chains_meta = ledger["publications"][0]["chains"]
        self.assertEqual([c["first_revision"] for c in chains_meta], [r0, r1])
        self.assertEqual([c["routes"] for c in chains_meta], [["corpus"], ["slice", "system"]])

    def test_chain_profile_policy_refuses_every_fail_closed_case(self):
        r1, r2, r3 = self.revs[1], self.revs[2], self.revs[3]
        route_map = dict(PROFILE_ROUTES)
        figs = {"before": FIGURES, "after": FIGURES}

        # Valid joined chain passes.
        clean = _make_chain([r1, r2, r3], embedded_figures=figs)
        self.assertEqual(
            land.chain_profile_policy(self.root, clean, r3, FakeProfiles(), route_map), [])

        # Wrong schema.
        bad_schema = _make_chain([r1, r2, r3], schema="quirin-measure-chain/99", embedded_figures=figs)
        found = land.chain_profile_policy(self.root, bad_schema, r3, FakeProfiles(), route_map)
        self.assertTrue(any("schema" in msg for msg in found), found)

        # Refused link.
        refused = _make_chain(
            [r1, r2, r3], status="refused", embedded_figures=figs,
            links=[{"between": [1, 2], "joined": False, "refused_because": [
                {"formula": "cx_refuse_revision", "field": "revision"}]}])
        found = land.chain_profile_policy(self.root, refused, r3, FakeProfiles(), route_map)
        self.assertTrue(any("chain link refused" in msg and "cx_refuse_revision" in msg
                            for msg in found), found)

        # Tampered status ("complete") with unjoined link still refuses fail-closed.
        tampered = _make_chain(
            [r1, r2, r3], status="complete", embedded_figures=figs,
            links=[{"between": [1, 2], "joined": False, "refused_because": []}])
        found = land.chain_profile_policy(self.root, tampered, r3, FakeProfiles(), route_map)
        self.assertTrue(any("chain link refused" in msg for msg in found), found)

        # Incomplete chain / route.
        incomplete = _make_chain(
            [r1, r2, r3], status="incomplete", embedded_figures=figs,
            route_overrides={"corpus": {"status": "incomplete",
                                        "incomplete_because": [{"step": 2, "cause": "unmatched"}]}})
        found = land.chain_profile_policy(self.root, incomplete, r3, FakeProfiles(), route_map)
        self.assertTrue(any("incomplete" in msg for msg in found), found)

        # Unattributed new Safe.
        unattr = _make_chain(
            [r1, r2, r3], embedded_figures=figs,
            unattributed_new_safe=[{"route": "corpus", "row": "f#0", "steps": [2]}])
        found = land.chain_profile_policy(self.root, unattr, r3, FakeProfiles(), route_map)
        self.assertTrue(any("unattributed new Safe" in msg for msg in found), found)

        # Row-level review flag (defense in depth).
        row_review = _make_chain(
            [r1, r2, r3], embedded_figures=figs,
            rows_by_route={"corpus": [{
                "row": "f#0", "verdicts": ["Unknown", "Unknown", "Safe"],
                "moved_in": [2], "net": ["Unknown", "Safe"], "pattern": "moved",
                "review": True, "disagreements": [],
            }]})
        found = land.chain_profile_policy(self.root, row_review, r3, FakeProfiles(), route_map)
        self.assertTrue(any("flagged for review" in msg for msg in found), found)

        # Mismatched tip revision.
        wrong_tip = _make_chain([r1, r2, self.revs[0]], embedded_figures=figs)
        found = land.chain_profile_policy(self.root, wrong_tip, r3, FakeProfiles(), route_map)
        self.assertTrue(any("does not match expected tip" in msg for msg in found), found)

        # Missing live profile across chains.
        missing_live = _make_chain([r1, r2, r3], routes=PROFILE_ROUTES[:2], embedded_figures=figs)
        found = land.chain_profile_policy(self.root, missing_live, r3, FakeProfiles(), route_map)
        self.assertEqual(found, ["fluent-bit-tail-pause: live profile not measured"])

        # Duplicate profile across multiple chains.
        dup_a = _make_chain([r1, r2, r3], routes=PROFILE_ROUTES[:2], embedded_figures=figs)
        dup_b = _make_chain([r1, r2, r3], routes=PROFILE_ROUTES[1:], embedded_figures=figs)
        found = land.chain_profile_policy(self.root, [dup_a, dup_b], r3, FakeProfiles(), route_map)
        self.assertIn("fluent-bit-system: measured by more than one route", found)

        # Figures moved since first_revision without baseline change.
        moved_figs = {"before": dict(FIGURES, rows=1), "after": FIGURES}
        moved = _make_chain([r1, r2, r3], embedded_figures=moved_figs)
        found = land.chain_profile_policy(self.root, moved, r3, FakeProfiles(), route_map)
        self.assertEqual(len(found), 3)
        self.assertIn(f"the figures moved since {r1} but the committed baseline did not", found[0])
        self.assertEqual(
            land.chain_profile_policy(
                self.root, moved, r3,
                FakeProfiles(baseline_moved_since_prior=[p for _, p in PROFILE_ROUTES]),
                route_map),
            [])

    def test_publish_refuses_bad_chains_without_publishing(self):
        r0, r1, r2, r3 = self.revs
        cases = [
            ("refused", dict(revs=[r1, r2, r3], status="refused",
                             links=[{"between": [1, 2], "joined": False, "refused_because": [
                                 {"formula": "cx_refuse_bundles", "field": "bundles"}]}]),
             "chain link refused"),
            ("incomplete", dict(revs=[r1, r2, r3], status="incomplete"), "incomplete"),
            ("unattributed", dict(revs=[r1, r2, r3],
                                  unattributed_new_safe=[{"route": "corpus", "row": "f#0", "steps": [2]}]),
             "unattributed new Safe"),
            ("mismatched-tip", dict(revs=[r0, r1, r2]), "does not match expected tip"),
        ]
        for label, kwargs, pattern in cases:
            with self.subTest(case=label):
                chain_path, tip_side, _ = self._write_chain_fixture(f"bad-{label}", **kwargs)
                with mock.patch.object(land, "evaluation_profiles", FakeProfiles()):
                    with self.assertRaisesRegex(ValueError, pattern):
                        land.publish(self.root, chains=[chain_path], tip_side=tip_side)
                self.assertFalse((self.root / "private/baselines").exists())
                self.assertFalse((self.root / "docs/development/landing-publications.json").exists())

    def test_publish_refuses_tampered_step_record_digest(self):
        r1, r2, r3 = self.revs[1], self.revs[2], self.revs[3]
        chain_path, tip_side, doc = self._write_chain_fixture("tampered-sha", [r1, r2, r3])
        # Tamper with step2's native-comparison.json after chain creation.
        step2 = Path(doc["steps"][1]["source"]["path"])
        step2.write_text(step2.read_text() + " ", encoding="utf-8")
        with mock.patch.object(land, "evaluation_profiles", FakeProfiles()):
            with self.assertRaisesRegex(ValueError, "digest mismatch"):
                land.publish(self.root, chains=[chain_path], tip_side=tip_side)


if __name__ == "__main__":
    unittest.main()
