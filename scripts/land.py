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

"""The integrator's post-gate landing sequence, and a check that the
regenerated records are fresh before the Python suite reruns (card
RECORDS-TOOLING; the sequence's single authority).

After `scripts/apply_amendments.py` writes a card's records and the landing
gate has run, the integrator:

1. writes the landing gate record `docs/reports/<card>/integration/gate.json`
   (only when the merged measurement differs from the card's own gate, as
   `docs/agents/operations.md` says; otherwise the card's `gate.json`);
2. regenerates the matrix: `python3 docs/reports/remaining-d02/build_matrix.py
   . --gate <gate.json>`;
3. regenerates the report index: `python3 scripts/build_docs_index.py`;
4. regenerates the per-rule contributions page:
   `python3 scripts/contribution_ledgers.py render` (card CONTRIBUTION-LEDGERS;
   the page names each live profile's baseline, so a landing that moves a
   baseline or adds a ledger changes it);
5. regenerates the unpublished-landings sentence of `docs/STATUS.md`:
   `python3 scripts/land.py unpublished --write` (card
   STATUS-REGROWTH-BY-PREPEND; `scripts/unpublished_landings.py` generates it
   from the landing gate records and the publication records, so the step-1
   gate record adds the landing; nobody edits the sentence by hand);
6. runs `python3 scripts/land.py check`, which must exit 0;
7. commits the records;
8. reruns the Python suite;
9. measures the committed landing revision on all live routes and publishes
   its immutable baseline with `python3 scripts/land.py publish`, which
   appends the publication to `docs/development/landing-publications.json`;
   then reruns `python3 scripts/land.py unpublished --write` and commits both.

Step 9 applies the evaluation-profile policy before it publishes (card
LANDING-PUBLISH-COMPLETION; `scripts/evaluation_profiles.py` owns the policy,
this applies it): every live profile must have been measured, and the landed
revision's figures must reproduce the baseline committed in that revision
(`evaluation_profiles.compare`, exit 0). A live figure that moved therefore
completes a landing only when the landing commits the new baseline with an
appended `baseline_history` entry and reason (`evaluation_profiles.py
record`); the history policy (`check_history`: append-only history, frozen
profiles never move) must hold, and figures that moved since the previous
published landing need a baseline change in that range. Anything else, a
missing figure or comparison included, refuses publication; the measurement
output is kept for the records.

The recurring landing failure this guards is the Python suite running before
step 2: a ledger edit changes `len(named_followups)` while
`dimensions.named_followups` still holds the old count, so
`test_build_matrix_sections` fails. `check` predicts that (and a stale
`dimensions.requirements` or report index) without running the suite, and
names the step to run first; likewise a stale contributions page and a stale
unpublished-landings sentence. It also fails while `docs/STATUS.md` exceeds
32 KiB (32,768 bytes): the page is current state, not a history, and the
bound is restored by the compaction procedure, not by raising it.

Usage:

    python3 scripts/land.py            # print the sequence
    python3 scripts/land.py record --gate PATH --label LABEL --merge CARD=REV [--merge ...] [--base REV] [--merge-revision REV] [--note TEXT] [--root DIR]
    python3 scripts/land.py check [--root DIR]
    python3 scripts/land.py unpublished [--write] [--root DIR]
    python3 scripts/land.py publish [--root DIR] [--previous SHA] [--inputs-base DIR] [--bootstrap]

`record` writes (or updates) a landing gate record JSON file with a validated
structured `landing` object (`quirin-landing-gate-record/1`, card
LANDING-GATE-RECORD-UNSTRUCTURED) alongside `note`. `check` exits 0 when the
records are fresh, 1 naming each stale record and the command that regenerates
it. `unpublished` prints every landing, published or not, and the records it
could not fully parse; `--write` rewrites the sentence between the
`<!-- unpublished-landings: ... -->` and `<!-- unpublished-landings:end -->`
lines of `docs/STATUS.md`.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(Path(__file__).resolve().parent))
import evaluation_profiles  # noqa: E402  (the profile policy's single authority)
import unpublished_landings  # noqa: E402  (the unpublished-landings sentence)
MATRIX = Path("docs/reviews/r0_3/acceptance_matrix.json")
MATRIX_COMMAND = "python3 docs/reports/remaining-d02/build_matrix.py . --gate <gate.json>"
INDEX_COMMAND = "python3 scripts/build_docs_index.py"
HYGIENE_COMMAND = "python3 scripts/check_report_hygiene.py"
CONTRIBUTIONS_COMMAND = "python3 scripts/contribution_ledgers.py render"
UNPUBLISHED_COMMAND = unpublished_landings.WRITE_COMMAND
STATUS = unpublished_landings.STATUS
STATUS_BYTE_LIMIT = 32 * 1024
STATUS_COMPACTION = (
    "compact it as docs/agents/operations.md#maintenance-cadence says (re-derive the figures "
    "from primary sources and move unique history verbatim into an indexed checkpoint; "
    "docs/reports/status-compact/README.md is the worked example), never by raising the bound")
# The dimensions whose name is a section they count (test_build_matrix_sections).
COUNTED_SECTIONS = ("requirements", "named_followups")
SEQUENCE = (
    "write the landing gate record docs/reports/<card>/integration/gate.json "
    "with a structured landing object (python3 scripts/land.py record --gate "
    "docs/reports/<card>/integration/gate.json --label <label> --merge <CARD>=<REV> "
    "...; when the merged measurement differs from the card's gate)",
    MATRIX_COMMAND,
    INDEX_COMMAND,
    CONTRIBUTIONS_COMMAND,
    UNPUBLISHED_COMMAND,
    "python3 scripts/land.py check",
    "git commit the records",
    "python3 -m unittest discover -s scripts/tests",
    "python3 scripts/land.py publish (live routes; after the full gate and records commit), "
    f"then {UNPUBLISHED_COMMAND} and git commit {unpublished_landings.PUBLICATIONS} with STATUS",
)


def git_revision(root, revision):
    result = subprocess.run(["git", "rev-parse", "--verify", f"{revision}^{{commit}}"],
                            cwd=root, capture_output=True, text=True, check=True)
    return result.stdout.strip()


def previous_published(root, sha):
    ancestors = subprocess.run(["git", "rev-list", "--first-parent", f"{sha}^"],
                               cwd=root, capture_output=True, text=True, check=True)
    for ancestor in ancestors.stdout.splitlines():
        if (root / "private/baselines" / ancestor).is_dir():
            return ancestor
    return None


def profile_policy(root, comparison, prior, profiles=None):
    """Refusals (empty: the landing may publish) of a measurement's `prev ->
    tip` comparison under the evaluation-profile policy (module doc, step 8).

    `root` is the clean landing checkout, so its working tree is the landed
    revision's; `prior` is the previous landing the `prev` side measured."""
    profiles = profiles or evaluation_profiles
    refusals = []
    try:
        live = sorted(name for name, record in profiles.load_profiles(root).items()
                      if record["policy"]["kind"] == "live")
    except (profiles.ProfileError, OSError, ValueError, KeyError) as error:
        return [f"the evaluation profiles cannot be read: {error}"]
    pair = [entry for entry in comparison.get("comparisons", [])
            if entry.get("before") == "prev" and entry.get("after") == "tip"]
    if len(pair) != 1:
        return ["the measurement has no single prev -> tip comparison"]
    routes = pair[0].get("routes") or {}
    by_profile = {}
    for definition in comparison.get("routes", []):
        name, profile = definition.get("name"), definition.get("profile")
        if profile in by_profile:
            refusals.append(f"{profile}: measured by more than one route")
        by_profile[profile] = name
    for profile in live:
        if profile not in by_profile:
            refusals.append(f"{profile}: live profile not measured")
    for profile, name in sorted(by_profile.items(), key=lambda item: str(item[0])):
        figures = (routes.get(name) or {}).get("figures") or {}
        after, before = figures.get("after"), figures.get("before")
        if not isinstance(after, dict) or not isinstance(before, dict):
            refusals.append(f"{profile}: route {name} has no figures on both sides")
            continue
        try:
            code, differences = profiles.compare(root, profile, after)
        except (profiles.ProfileError, OSError, ValueError, KeyError) as error:
            refusals.append(f"{profile}: cannot compare: {error}")
            continue
        if code == 2:
            refusals.append(f"{profile}: " + "; ".join(differences))
        elif code != 0:
            refusals.append(
                f"{profile}: the landed figures moved from the committed baseline; commit the "
                "new baseline with an appended baseline_history entry and reason "
                "(evaluation_profiles.py record) in the landing: " + "; ".join(differences))
        elif before != after:
            try:
                old = profiles._record_at(root, prior, profile)
            except (profiles.ProfileError, OSError, ValueError) as error:
                refusals.append(f"{profile}: cannot read the record at {prior}: {error}")
                continue
            new = profiles._load_profile(root, profile)
            if old is not None and old["baseline"]["sha256"] == new["baseline"]["sha256"]:
                refusals.append(f"{profile}: the figures moved since {prior} but the committed "
                                "baseline did not")
    try:
        profiles.check_history(root)
    except (profiles.ProfileError, OSError, ValueError, KeyError) as error:
        refusals.append(f"profile history policy: {error}")
    return refusals


def publish(root, previous=None, inputs_base=Path("/media/Data/GitHub/quirin-lang"),
            bootstrap=False):
    """Measure a committed landing and publish its verified, immutable routes."""
    sha = git_revision(root, "HEAD")
    published_prior = previous_published(root, sha) if previous is None else None
    prior = git_revision(root, previous or published_prior or "HEAD^1")
    if prior == sha:
        raise ValueError("previous revision equals landing revision")
    ancestor = subprocess.run(["git", "merge-base", "--is-ancestor", prior, sha],
                              cwd=root, check=False)
    if ancestor.returncode != 0:
        raise ValueError(f"previous revision {prior} is not an ancestor of {sha}")
    status = subprocess.run(["git", "status", "--porcelain"], cwd=root,
                            capture_output=True, text=True, check=True)
    if status.stdout.strip():
        raise ValueError("landing tree must be clean before publication")
    executable = root / "target/release/quirin-audit"
    plugin = root / "target/release/quirin-audit-measure"
    if not executable.is_file() or not plugin.is_file():
        raise ValueError("release audit host and measure plugin must be built first")
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    output = root / "private/measure" / f"landing-{sha}-{stamp}"
    baseline = root / "private/baselines" / sha
    if baseline.exists():
        raise ValueError(f"landing baseline already exists: {baseline}")
    publication_ledger(root, sha)
    if not inputs_base.is_dir():
        raise ValueError(f"prepared inputs root is absent: {inputs_base}")
    prior_baseline = root / "private/baselines" / prior
    if not prior_baseline.is_dir() and not bootstrap:
        raise ValueError(f"previous baseline is absent: {prior_baseline}; use --bootstrap only for the first publication")
    if bootstrap and prior_baseline.is_dir():
        raise ValueError(f"previous baseline exists: {prior_baseline}; omit --bootstrap to verify reuse")
    previous_side = f"rev:{prior}" if bootstrap else f"baseline:{prior}"
    command = [str(executable), "--plugin-path", str(executable.parent),
               "--output", str(output), "--timeout-ms", "36000000", "measure",
               "--inputs", str(root / "crates/quirin-audit-plugin-measure/inputs/live.json"),
               "--inputs-base", str(inputs_base),
               "--side", f"prev={previous_side}", "--side", f"tip=rev:{sha}"]
    print(f"land: measuring {prior} -> {sha} at {output}", flush=True)
    subprocess.run(command, cwd=root, check=True)
    side = output / "sides/tip"
    record = output / "native-comparison.json"
    if not side.is_dir() or not record.is_file():
        raise ValueError("measurement did not produce a tip side and comparison")
    refusals = profile_policy(root, json.loads(record.read_text(encoding="utf-8")), prior)
    if refusals:
        raise ValueError("the landing does not complete; nothing published (measurement kept "
                         f"at {output}):\n  " + "\n  ".join(refusals))
    subprocess.run([str(executable), "--plugin-path", str(executable.parent),
                    "--output", str(baseline), "measure", "publish", "--from", str(side)],
                   cwd=root, check=True)
    record_publication(root, sha, prior, stamp, bootstrap)
    return baseline


def publication_ledger(root, sha):
    """The committed publication record, checked before anything is measured
    or published; refused when malformed or when it already records `sha`."""
    path = root / unpublished_landings.PUBLICATIONS
    if path.is_file():
        document = json.loads(path.read_text(encoding="utf-8"))
    else:
        document = {"schema": unpublished_landings.PUBLICATIONS_SCHEMA, "publications": []}
    if (not isinstance(document, dict)
            or document.get("schema") != unpublished_landings.PUBLICATIONS_SCHEMA
            or not isinstance(document.get("publications"), list)):
        raise ValueError(f"{unpublished_landings.PUBLICATIONS} is not a "
                         f"{unpublished_landings.PUBLICATIONS_SCHEMA} record")
    if any(isinstance(entry, dict) and entry.get("revision") == sha
           for entry in document["publications"]):
        raise ValueError(f"{unpublished_landings.PUBLICATIONS} already records {sha}")
    return document


def record_publication(root, sha, prior, stamp, bootstrap=False):
    """Append a publication to the committed publication record, which the
    unpublished-landings sentence reads (a publication that moves no baseline
    leaves no other committed trace). `bootstrap` records that the previous
    side was measured as `rev:` (no previous baseline): the sentence names the
    first publication after a chain break as the new chain's bootstrap (card
    LIVE-ROUTES-REBASELINE)."""
    path = root / unpublished_landings.PUBLICATIONS
    document = publication_ledger(root, sha)
    entry = {"revision": sha, "previous": prior, "published_at": stamp,
             "baseline": f"private/baselines/{sha}"}
    if bootstrap:
        entry["bootstrap"] = True
    document["publications"].append(entry)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8")


def stale_records(root):
    """Each stale record as `(what, regenerating command)`."""
    stale = []
    try:
        matrix = json.loads((root / MATRIX).read_text(encoding="utf-8"))
        dimensions = matrix["dimensions"]
        for section in COUNTED_SECTIONS:
            if dimensions[section] != len(matrix[section]):
                stale.append((f"{MATRIX} dimensions.{section} is {dimensions[section]} against "
                              f"{len(matrix[section])} entries", MATRIX_COMMAND))
    except (OSError, ValueError, KeyError, TypeError) as error:
        stale.append((f"{MATRIX} cannot be read as the acceptance matrix ({error!r})",
                      MATRIX_COMMAND))
    index = subprocess.run([sys.executable, str(root / "scripts/build_docs_index.py"), "--check",
                            "--root", str(root)],
                           capture_output=True, text=True)
    if index.returncode != 0:
        stale.append(("docs/reports/INDEX.md: " + (index.stderr or index.stdout).strip(),
                      INDEX_COMMAND))
    hygiene = root / "scripts/check_report_hygiene.py"
    if hygiene.is_file():
        report_hygiene = subprocess.run([sys.executable, str(hygiene), "--root", str(root)],
                                        capture_output=True, text=True)
        if report_hygiene.returncode != 0:
            stale.append(((report_hygiene.stderr or report_hygiene.stdout).strip(), HYGIENE_COMMAND))
    ledgers = root / "scripts/contribution_ledgers.py"
    if ledgers.is_file():
        page = subprocess.run([sys.executable, str(ledgers), "--root", str(root), "render",
                               "--check"], capture_output=True, text=True)
        if page.returncode != 0:
            stale.append(((page.stderr or page.stdout).strip(), CONTRIBUTIONS_COMMAND))
    stale += status_problems(root)
    return stale


def status_problems(root):
    """The STATUS size bound and the generated sentence, as `(what, command)`."""
    found = []
    path = root / STATUS
    try:
        size = path.stat().st_size
    except OSError as error:
        return [(f"{STATUS} cannot be read ({error})", UNPUBLISHED_COMMAND)]
    if size > STATUS_BYTE_LIMIT:
        found.append((f"{STATUS} is {size:,} bytes, over the {STATUS_BYTE_LIMIT:,}-byte bound",
                      STATUS_COMPACTION))
    try:
        old, new, _ = unpublished_landings.generated_status(root)
    except unpublished_landings.LandingError as error:
        return found + [(f"the unpublished-landings sentence cannot be generated: {error}",
                         UNPUBLISHED_COMMAND)]
    if old != new:
        found.append((f"{STATUS}'s unpublished-landings sentence differs from the landing gate "
                      "and publication records", UNPUBLISHED_COMMAND))
    return found


def parse_merge_spec(spec):
    """Parse a CLI `--merge` argument of the form `CARD=REVISION` or
    `CARD:REVISION` into `{"card": CARD, "revision": REVISION}`."""
    if "=" in spec:
        card, revision = spec.rsplit("=", 1)
    elif ":" in spec:
        card, revision = spec.rsplit(":", 1)
    else:
        raise ValueError(f"--merge {spec!r} must be formatted as CARD=REVISION or CARD:REVISION")
    return {"card": card.strip(), "revision": revision.strip()}


def record_landing_gate(root, gate_path, label, merges, base=None, merge_revision=None,
                        note=None, gate_fields=None):
    """Emit a validated structured `landing` object alongside `note` into a
    landing gate record JSON file (card LANDING-GATE-RECORD-UNSTRUCTURED)."""
    target = Path(gate_path)
    if not target.is_absolute():
        target = Path(root) / target
    landing = unpublished_landings.build_landing(
        label=label, merges=merges, base=base, merge_revision=merge_revision)
    return unpublished_landings.write_landing_gate(
        target, landing, gate_fields=gate_fields, note=note)


def unpublished(root, write=False):
    """`land.py unpublished [--write]` (module doc)."""
    for line in unpublished_landings.listing(root):
        print(line)
    if write:
        old, new, _ = unpublished_landings.generated_status(root)
        if old != new:
            (root / STATUS).write_text(new, encoding="utf-8")
            print(f"land: rewrote the unpublished-landings sentence of {STATUS}")
        else:
            print(f"land: the unpublished-landings sentence of {STATUS} is current")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("command", nargs="?",
                        choices=("sequence", "record", "check", "publish", "unpublished"),
                        default="sequence")
    parser.add_argument("--write", action="store_true",
                        help="unpublished: rewrite the sentence in docs/STATUS.md")
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--gate", type=Path,
                        help="record: landing gate record JSON path")
    parser.add_argument("--label",
                        help="record: landing label (for example r125)")
    parser.add_argument("--merge", action="append", default=[],
                        help="record: merged card and revision as CARD=REV or CARD:REV (repeatable)")
    parser.add_argument("--base",
                        help="record: optional base main revision (7-40 hex chars)")
    parser.add_argument("--merge-revision",
                        help="record: optional merge commit revision (7-40 hex chars)")
    parser.add_argument("--note",
                        help="record: optional human-readable note (defaults to existing note or generated summary)")
    parser.add_argument("--previous", help="previous landing revision (default: nearest published first-parent ancestor; HEAD^1 for bootstrap)")
    parser.add_argument("--inputs-base", type=Path,
                        default=Path("/media/Data/GitHub/quirin-lang"),
                        help="root of prepared live route inputs")
    parser.add_argument("--bootstrap", action="store_true",
                        help="measure the previous revision when starting the first baseline")
    args = parser.parse_args(argv)
    if args.command == "sequence":
        for number, step in enumerate(SEQUENCE, 1):
            print(f"{number}. {step}")
        return 0
    if args.command == "record":
        if not args.gate or not args.label or not args.merge:
            print("land: record requires --gate, --label and at least one --merge CARD=REV",
                  file=sys.stderr)
            return 1
        try:
            merges = [parse_merge_spec(spec) for spec in args.merge]
            record_landing_gate(
                args.root.resolve(),
                args.gate,
                label=args.label,
                merges=merges,
                base=args.base,
                merge_revision=args.merge_revision,
                note=args.note,
            )
        except (OSError, ValueError, unpublished_landings.LandingError) as error:
            print(f"land: record failed: {error}", file=sys.stderr)
            return 1
        print(f"land: recorded structured landing {args.label} in {args.gate}")
        return 0
    if args.command == "publish":
        try:
            baseline = publish(args.root.resolve(), args.previous, args.inputs_base.resolve(),
                               args.bootstrap)
        except (OSError, ValueError, subprocess.CalledProcessError) as error:
            print(f"land: publication failed: {error}", file=sys.stderr)
            return 1
        print(f"land: published {baseline}")
        return 0
    if args.command == "unpublished":
        try:
            unpublished(args.root.resolve(), args.write)
        except (OSError, unpublished_landings.LandingError) as error:
            print(f"land: unpublished: {error}", file=sys.stderr)
            return 1
        return 0
    stale = stale_records(args.root.resolve())
    for what, command in stale:
        print(f"land: stale: {what}; run first: {command}", file=sys.stderr)
    if stale:
        print("land: regenerate, then rerun `python3 scripts/land.py check` before the Python "
              "suite", file=sys.stderr)
        return 1
    print("land: matrix dimensions, report index, contributions page and the "
          "unpublished-landings sentence are fresh; STATUS is within its size bound")
    return 0


if __name__ == "__main__":
    sys.exit(main())
