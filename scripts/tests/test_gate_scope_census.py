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

"""The scoper's run-time attribution against an observed read census.

Card GATE-SCOPE-PRECISE-SELECTION (R1, GATE-SCOPE-RUNTIME-READS-HEURISTIC).
``scripts/gate_read_census.py`` ran every root-workspace test executable under
strace and recorded the repository paths each one read
(``docs/reports/gate-scope-precise-selection/read-census.json``).  These
tests hold the scoper's model of this tree to that observation:

* every tracked file a unit was seen reading selects that unit (its crate as a
  whole, or that test target) -- no observed reader is dropped;
* every walker entry is walked: some unit compiling its source was seen
  reading a file it declares (a declaration is not decoration);
* every directory literal is declared, and no declaration is stale.

The census is the evidence of one commit.  A unit or file that no longer
exists is skipped, and a test that starts reading a new path through data is
not seen until the census is recorded again (the landing gate stays the
arbiter).
"""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import gate_scope as scope_mod  # noqa: E402

REPO_ROOT = Path(__file__).resolve().parents[2]
CENSUS = REPO_ROOT / "docs/reports/gate-scope-precise-selection/read-census.json"
CARD_GATE_BASE_ENV = "QUIRIN_CARD_GATE_BASE"
LANDING_GATE_ENV = "QUIRIN_LANDING_GATE"
# Maximum unobserved testable root units before a read-census refresh is due.
# Non-testable targets (examples, build scripts, test=false bins/libs) are not
# run by `cargo test` or `gate_read_census.py` and are excluded by `unit_targets`.
MAX_UNOBSERVED_UNITS = 50


def unit_targets(model):
    """Unit id -> (crate, Target), for the root workspace's test-run targets."""
    targets_by_uid = {}
    for name, targets in model.targets.items():
        if model.crates[name].workspace != "root":
            continue
        for target in targets:
            if not target.test:
                continue
            targets_by_uid[scope_mod.unit_uid(name, target)] = (name, target)
    return targets_by_uid


def unit_ids(model):
    """Unit id -> crate, for the root workspace's test-run targets."""
    return {uid: crate for uid, (crate, _target) in unit_targets(model).items()}


def card_added_paths(base: str, root: Path = REPO_ROOT) -> set[str]:
    """Repository-relative paths added since ``base`` (committed, staged, or untracked)."""
    added: set[str] = set()
    for args in (
        ("diff", "--diff-filter=A", "--name-only", f"{base}...HEAD"),
        ("diff", "--diff-filter=A", "--name-only", "--cached"),
        ("ls-files", "--others", "--exclude-standard"),
    ):
        proc = subprocess.run(
            ["git", "-C", str(root), *args],
            capture_output=True, text=True,
        )
        if proc.returncode != 0:
            raise AssertionError(f"git {' '.join(args)} failed: {proc.stderr.strip()}")
        for line in proc.stdout.splitlines():
            if line.strip():
                added.add(line.strip())
    return added


def check_census_coverage(
    census_units,
    tree_units,
    *,
    card_added_units=(),
    max_unobserved: int = MAX_UNOBSERVED_UNITS,
):
    """Verify the read census covers the root workspace's test-run targets.

    Replaces the fixed 0.9 ratio over all cargo targets (GATE-SCOPE-READ-CENSUS-FLOOR):
    counts only testable targets (``target.test``), fails closed if the census is
    empty or unobserved units exceed ``max_unobserved`` (or reach half the suite),
    and names every unobserved unit plus the packages to re-record.  On a card gate
    (``QUIRIN_CARD_GATE_BASE`` set, not ``QUIRIN_LANDING_GATE=1``), test targets
    whose source files were added since the card base are excused so a card adding
    a root test binary is never blocked by the census floor.
    """
    tree_set = set(tree_units)
    census_set = set(census_units)
    if not tree_set:
        raise AssertionError("no testable root units found in workspace model")
    present = census_set & tree_set
    if not present:
        raise AssertionError(
            f"read census observes 0 of {len(tree_set)} testable root units "
            "(census empty or unit-id format mismatch)"
        )
    unobserved = sorted(tree_set - census_set)
    excused_set = set(card_added_units)
    excused = [uid for uid in unobserved if uid in excused_set]
    counted = [uid for uid in unobserved if uid not in excused_set]
    if len(counted) > max_unobserved or len(present) <= len(counted):
        packages = sorted({uid.split("::", 1)[0] for uid in counted})
        pkg_hint = ",".join(packages)
        excused_note = f" ({len(excused)} added since card base excused)" if excused else ""
        lines = [
            f"read census covers {len(present)} of {len(tree_set)} testable root units; "
            f"{len(counted)} unobserved exceeds cap {max_unobserved}{excused_note}:",
            *(f"  - {uid}" for uid in counted),
            f"re-record with: python3 scripts/gate_read_census.py record "
            f"--packages {pkg_hint} --log-dir private/census",
        ]
        raise AssertionError("\n".join(lines))
    return {"observed": len(present), "unobserved": counted, "excused": excused}


@unittest.skipIf(shutil.which("cargo") is None or shutil.which("git") is None,
                 "cargo or git is not installed")
class CensusAgreesWithTheModel(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.model = scope_mod.real_model()
        cls.census = json.loads(CENSUS.read_text(encoding="utf-8"))
        cls.tracked = set(cls.model.files)
        cls.unit_targets = unit_targets(cls.model)
        cls.units = {uid: crate for uid, (crate, _target) in cls.unit_targets.items()}
        cls.cache = {}

    def scope(self, path):
        if path not in self.cache:
            self.cache[path] = scope_mod.plan([path], self.model, lean=False)
        return self.cache[path]

    def test_the_census_covers_the_suite(self):
        self.assertEqual(self.census["schema"], "quirin-gate-read-census/1")
        landing = os.environ.get(LANDING_GATE_ENV) == "1"
        base = None if landing else (os.environ.get(CARD_GATE_BASE_ENV) or None)
        card_added = ()
        if base:
            added_paths = card_added_paths(base)
            card_added = [
                uid for uid, (_crate, target) in self.unit_targets.items()
                if target.src_path in added_paths
            ]
        check_census_coverage(
            self.census["units"],
            self.units,
            card_added_units=card_added,
        )

    def test_every_observed_read_selects_its_unit(self):
        missed = []
        for uid, unit in sorted(self.census["units"].items()):
            if uid not in self.units:
                continue  # removed or renamed since the census
            for path in unit["read"]:
                if path not in self.tracked:
                    continue  # generated or untracked: no diff names it
                if not scope_mod.selects(self.scope(path), uid):
                    missed.append(f"{uid} reads {path}")
        self.assertEqual(missed, [], "observed readers the scoper drops:\n" + "\n".join(missed))

    def test_every_walker_entry_is_walked(self):
        table = scope_mod.load_table()
        unwalked = []
        for entry in table["walkers"]:
            if not entry["reads"]:
                continue
            crates = {name for (name, path) in self.model.file_units if path == entry["source"]}
            nontest = {name for (name, path) in self.model.file_nontest if path == entry["source"]}
            crates |= nontest | set(self.model.reverse_closure(nontest))
            units = {uid for uid, crate in self.units.items() if crate in crates}
            observed = [self.census["units"][uid] for uid in units if uid in self.census["units"]]
            if not observed:
                # Provider-workspace code: the census traces the root suite only.
                self.assertTrue(all(self.model.crates[c].workspace == "providers"
                                    for c in crates), entry)
                continue
            reads = {path for unit in observed for path in unit["read"]}
            regexes = [scope_mod.glob_regex(pattern) for pattern in entry["reads"]]
            literal = entry["literal"]
            # A listing walks too: a directory opened at or under the literal,
            # or a `git ls-files` whose pathspec covers it.
            listed = any(d == literal or d.startswith(literal + "/")
                         for unit in observed for d in unit["dirs"]) or any(
                arg in (".", literal) or literal.startswith(arg.rstrip("/") + "/")
                for unit in observed for spec in unit["ls_files"]
                for arg in json.loads(spec) if not arg.startswith("-"))
            if not listed and not any(regex.match(path) for path in reads for regex in regexes):
                unwalked.append(f"{entry['source']} {entry['literal']}")
        self.assertEqual(unwalked, [], "walker entries no observed unit walks")

    def test_every_directory_literal_is_declared(self):
        self.assertEqual(
            [f"{site['source']}: {site['literal']}" for site in self.model.undeclared], [],
            "declare these sites in scripts/gate_scope_walkers.json")

    def test_no_walker_entry_is_stale(self):
        self.assertEqual(self.model.stale_walkers(), [])


class CensusCoverageCheckControls(unittest.TestCase):
    """Positive and negative controls for GATE-SCOPE-READ-CENSUS-FLOOR."""

    def test_unit_targets_excludes_non_testable_and_provider_targets(self):
        class StubModel:
            crates = {
                "root-crate": scope_mod.Crate("root-crate", "root", "crates/root-crate", set()),
                "prov-crate": scope_mod.Crate("prov-crate", "providers", "providers/prov-crate", set()),
            }
            targets = {
                "root-crate": [
                    scope_mod.Target("root_crate", ("lib",), "crates/root-crate/src/lib.rs", True),
                    scope_mod.Target("it_a", ("test",), "crates/root-crate/tests/it_a.rs", True),
                    scope_mod.Target("demo", ("example",), "crates/root-crate/examples/demo.rs", False),
                    scope_mod.Target("build-script-build", ("custom-build",), "crates/root-crate/build.rs", False),
                    scope_mod.Target("cli", ("bin",), "crates/root-crate/src/main.rs", False),
                ],
                "prov-crate": [
                    scope_mod.Target("prov_test", ("test",), "providers/prov-crate/tests/prov_test.rs", True),
                ],
            }

        got = unit_ids(StubModel())
        self.assertEqual(
            got,
            {
                "root-crate::lib::root_crate": "root-crate",
                "root-crate::test::it_a": "root-crate",
            },
        )

    def test_positive_control_within_cap_passes(self):
        tree = [f"pkg::test::t{i}" for i in range(10)]
        census = tree[:8]
        result = check_census_coverage(census, tree, max_unobserved=2)
        self.assertEqual(result["observed"], 8)
        self.assertEqual(result["unobserved"], ["pkg::test::t8", "pkg::test::t9"])
        self.assertEqual(result["excused"], [])

    def test_positive_control_card_added_unit_excused_at_cap(self):
        tree = [f"pkg::test::t{i}" for i in range(10)] + ["pkg::test::card_new"]
        census = tree[:8]
        result = check_census_coverage(
            census,
            tree,
            card_added_units=("pkg::test::card_new",),
            max_unobserved=2,
        )
        self.assertEqual(result["observed"], 8)
        self.assertEqual(result["unobserved"], ["pkg::test::t8", "pkg::test::t9"])
        self.assertEqual(result["excused"], ["pkg::test::card_new"])

    def test_negative_control_empty_census_fails_closed(self):
        tree = ["pkg::test::t0", "pkg::test::t1"]
        with self.assertRaises(AssertionError) as ctx:
            check_census_coverage([], tree, max_unobserved=50)
        self.assertIn("observes 0 of 2", str(ctx.exception))

    def test_negative_control_over_cap_names_unobserved_units_and_packages(self):
        tree = [
            "pkg-a::test::t0",
            "pkg-a::test::t1",
            "pkg-a::test::t2",
            "pkg-a::test::t3",
            "pkg-a::test::unobs_a",
            "pkg-b::test::unobs_b",
            "pkg-b::test::unobs_c",
        ]
        census = tree[:4]
        with self.assertRaises(AssertionError) as ctx:
            check_census_coverage(census, tree, max_unobserved=2)
        message = str(ctx.exception)
        self.assertIn("3 unobserved exceeds cap 2", message)
        self.assertIn("pkg-a::test::unobs_a", message)
        self.assertIn("pkg-b::test::unobs_b", message)
        self.assertIn("pkg-b::test::unobs_c", message)
        self.assertIn("--packages pkg-a,pkg-b", message)

    def test_negative_control_majority_unobserved_fails_closed(self):
        tree = ["pkg::test::t0", "pkg::test::t1", "pkg::test::t2"]
        census = ["pkg::test::t0"]
        with self.assertRaises(AssertionError) as ctx:
            check_census_coverage(census, tree, max_unobserved=50)
        self.assertIn("pkg::test::t1", str(ctx.exception))
        self.assertIn("pkg::test::t2", str(ctx.exception))

    def test_negative_control_card_excusal_does_not_hide_base_overflow(self):
        tree = [f"pkg::test::t{i}" for i in range(10)] + ["pkg::test::card_new"]
        census = tree[:7]  # 3 pre-existing unobserved > max_unobserved=2
        with self.assertRaises(AssertionError) as ctx:
            check_census_coverage(
                census,
                tree,
                card_added_units=("pkg::test::card_new",),
                max_unobserved=2,
            )
        message = str(ctx.exception)
        self.assertIn("3 unobserved exceeds cap 2", message)
        self.assertIn("1 added since card base excused", message)
        self.assertIn("pkg::test::t7", message)
        self.assertNotIn("pkg::test::card_new", message)


if __name__ == "__main__":
    unittest.main()
