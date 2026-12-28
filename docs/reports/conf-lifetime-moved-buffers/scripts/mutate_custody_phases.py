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
"""Mutate each check of the moved-Buffer slice of card CONF-LIFETIME-SOURCE-SHAPES.

A test must fail for each. The lowering was rewritten, so the mutations of the
two earlier slices are here too, at their new anchors.

Run from the repository root. Every mutation replaces one exact text, runs the
card's unit and integration tests, and restores the file by rewriting its bytes.
The unmutated tree must pass before the first and after the last mutation. Exit 0 needs every mutation caught.
"""

from __future__ import annotations

from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
LIVENESS = "crates/qcore-core/src/generation_liveness.rs"
SLOT = [sys.executable, "scripts/gate_slot.py", "build", "--"]
TESTS = (
    [*SLOT, "cargo", "test", "-q", "-p", "qcore-core", "--lib", "generation_liveness", "--", "--test-threads", "2"],
    [*SLOT, "cargo", "test", "-q", "-p", "qcore-compiler", "--test", "generation_liveness_source", "--", "--test-threads", "2"],
)
MUTATIONS = [
    # The earlier slices' checks, at their new place in the rewritten lowering.
    ("undestroyed-generation", LIVENESS,
     ".find(|(resource, _)| !certificate", ".find(|(resource, _)| false && !certificate"),
    ("zero-share", LIVENESS, "if share == 0 {", "if share == 0 && false {"),
    ("borrowers-hold-nothing", LIVENESS,
     "                    .insert(narrow(borrower)?);", "                    .insert(narrow(borrower)? * 0);"),
    ("lend-is-not-a-use", LIVENESS,
     "                    .insert(narrow(borrower)?);\n                events.push(access(0, phase.id, AccessKind::Read));",
     "                    .insert(narrow(borrower)?);"),
    ("return-is-not-a-use", LIVENESS,
     "                let phase = phases.for_root(generation, events)?;\n                events.push(access(0, phase.id, AccessKind::Read));",
     "                let _ = generation;"),
    ("destroy-is-not-lowered", LIVENESS,
     "            LivenessFact::Destroy { task, generation } => events.push(ConcurrentEvent::Destroy {",
     "            LivenessFact::Destroy { .. } if true => {}\n"
     "            LivenessFact::Destroy { task, generation } => events.push(ConcurrentEvent::Destroy {"),
    ("borrower-older-than-the-write", LIVENESS,
     "&& !unordered.contains(&(generation, borrower))",
     "&& (true || !unordered.contains(&(generation, borrower)))"),
    ("creation-is-not-a-payload-write", LIVENESS,
     "                }\n                unordered.extend(spawned.iter().map(|&task| (generation, task)));",
     "                }"),
    ("write-is-not-an-ordering-point", LIVENESS,
     "            LivenessFact::Write { task, generation } => {\n                unordered.extend(spawned.iter().map(|&task| (generation, task)));",
     "            LivenessFact::Write { task, generation } => {\n                let _ = generation;"),
    ("write-in-a-lent-phase", LIVENESS, "if phase.lent {", "if phase.lent && false {"),
    ("lend-in-a-written-phase", LIVENESS, "if phase.written {", "if phase.written && false {"),
    ("phase-ends-unchecked", LIVENESS,
     "        events.push(ConcurrentEvent::Destroy {\n            task: 0,\n            resource: self.current(generation)?.id,\n        });",
     "        let _ = &events;"),
    ("write-lowered-as-a-read", LIVENESS,
     "events.push(access(0, phase.id, AccessKind::Write));",
     "events.push(access(0, phase.id, AccessKind::Read));"),
    ("write-not-lowered", LIVENESS,
     "                events.push(access(0, phase.id, AccessKind::Write));\n", ""),
    ("borrower-reads-the-current-phase", LIVENESS,
     "match self.lent.get(&(task, generation)) {",
     "match self.lent.get(&(task, generation)).filter(|_| false) {"),
    ("phase-takes-a-later-generations-number", LIVENESS,
     "phases.last = phases.last.max(narrow(generation)?);",
     "phases.last = phases.last.max(1);\n            narrow(generation)?;"),
    ("phase-numbers-wrap", LIVENESS,
     ".checked_add(1)\n            .ok_or(LivenessRefusal::IdentityOutOfRange)?;",
     ".wrapping_add(1);"),
    ("source-write-dropped", LIVENESS,
     "                self.path.facts.push(LivenessFact::Write {\n                    task: ROOT_TASK,\n                    generation,\n                });",
     "                let _ = generation;"),
    ("observed-write-taken-as-the-roots", LIVENESS,
     "            ObservedEvent::Written { task, buffer, .. } => LivenessFact::Write {\n                task: *task,",
     "            ObservedEvent::Written { task, buffer, .. } => LivenessFact::Write {\n                task: *task * 0,"),
    ("observed-write-skipped", LIVENESS,
     "            ObservedEvent::Written { task, buffer, .. } => LivenessFact::Write {",
     "            ObservedEvent::Written { .. } if true => continue,\n"
     "            ObservedEvent::Written { task, buffer, .. } => LivenessFact::Write {"),
    # This slice's: custody and its edges.
    ("move-edge-is-a-constant", LIVENESS,
     "synchronized: creating == Some(child),", "synchronized: true,"),
    ("a-move-keeps-the-creation-open", LIVENESS,
     "            _ => None,\n        };\n        match *fact {",
     "            _ => creating,\n        };\n        match *fact {"),
    ("return-edge-is-a-constant", LIVENESS,
     "synchronized: facts.get(index + 1) == Some(&LivenessFact::Join { child }),", "synchronized: true,"),
    ("move-while-lent", LIVENESS,
     "                let phase = phases.advance(generation, events)?;\n                let to = narrow(child)?;",
     "                let phase = phases.current(generation)?;\n                let to = narrow(child)?;"),
    ("creator-shares-the-workers-phase", LIVENESS,
     "phases.holders.insert(phase.id, BTreeSet::from([to]));",
     "phases.holders.insert(phase.id, BTreeSet::from([0, to]));"),
    ("worker-write-lowered-as-a-read", LIVENESS,
     "events.push(access(narrow(task)?, phase, AccessKind::Write));",
     "events.push(access(narrow(task)?, phase, AccessKind::Read));"),
    ("creator-uses-the-returned-phase", LIVENESS, "if phase.returned {", "if phase.returned && false {"),
    ("creator-takes-an-unreturned-phase", LIVENESS, "if phase.returned {", "if phase.returned || true {"),
    ("return-is-not-an-ordering-point", LIVENESS,
     "            LivenessFact::MoveBack { generation, .. } => {\n                unordered.extend(spawned.iter().map(|&task| (generation, task)));",
     "            LivenessFact::MoveBack { generation, .. } => {\n                let _ = generation;"),
    ("worker-write-is-no-act", LIVENESS,
     "                if task != ROOT_TASK {\n                    acted.insert(task);\n                }\n", "                let _ = task;\n"),
    # The source paths.
    ("source-move-dropped", LIVENESS,
     "                    .extend(moved.iter().map(", "                    .extend(moved.iter().take(0).map("),
    ("source-moves-in-argument-order", LIVENESS, "                moved.sort_unstable();\n", ""),
    ("worker-write-dropped", LIVENESS,
     "WorkerUse::Write => LivenessFact::Write { task, generation },",
     "WorkerUse::Write => LivenessFact::Access { task, generation },"),
    ("worker-drop-dropped", LIVENESS,
     "WorkerUse::Drop => LivenessFact::Destroy { task, generation },",
     "WorkerUse::Drop => LivenessFact::Access { task, generation },"),
    ("moved-name-outlives-the-return", LIVENESS,
     "                    self.buffers.retain(|_, named| *named != generation);\n", ""),
    # The observation.
    ("observed-move-not-derived", LIVENESS,
     "facts.extend(moved_into(events, *child).into_iter().map(",
     "facts.extend(moved_into(events, *child).into_iter().take(0).map("),
    ("a-loan-does-not-deny-a-move", LIVENESS,
     "moved.difference(&lent).copied().collect()", "moved.difference(&BTreeSet::new()).copied().collect::<BTreeSet<_>>().into_iter().filter(|_| lent.len() < 9).collect()"),
    ("observed-root-result-is-a-return", LIVENESS,
     "            } if *task != ROOT_TASK => LivenessFact::MoveBack {", "            } => LivenessFact::MoveBack {"),
]


def outcome() -> str:
    """`pass`, `caught: <failing tests>` or `build error`."""
    for command in TESTS:
        run = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
        if run.returncode == 0:
            continue
        failed = sorted(
            {line.split()[1] for line in run.stdout.splitlines()
             if line.startswith("---- ") and line.endswith(" stdout ----")})
        return f"caught: {', '.join(failed)}" if failed else "build error"
    return "pass"


def main() -> int:
    bad = 0
    result = outcome()
    print(f"unmutated: {result}", flush=True)
    if result != "pass":
        return 1
    wanted = set(sys.argv[1:])
    for name, relative, old, new in MUTATIONS:
        if wanted and name not in wanted:
            continue
        path = ROOT / relative
        original = path.read_bytes()
        text = original.decode()
        if text.count(old) != 1:
            raise SystemExit(f"{name}: anchor occurs {text.count(old)} times")
        text = text.replace(old, new)
        try:
            path.write_bytes(text.encode())
            result = outcome()
        finally:
            path.write_bytes(original)
        if path.read_bytes() != original:
            raise SystemExit(f"{name}: restore failed")
        bad += not result.startswith("caught")
        print(f"{name}: {result}", flush=True)
    result = outcome()
    print(f"unmutated: {result}", flush=True)
    return int(bad > 0 or result != "pass")


if __name__ == "__main__":
    sys.exit(main())
