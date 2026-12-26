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
"""Mutate each check of card CONF-LIFETIME-SOURCE-SHAPES and require a test to fail.

The lowering was rewritten, so the predecessor's mutations of it are here too.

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
    # The predecessor's checks, at their new place in the rewritten lowering.
    ("undestroyed-generation", LIVENESS,
     ".find(|(resource, _)| !certificate", ".find(|(resource, _)| false && !certificate"),
    ("zero-share", LIVENESS, "if share == 0 {", "if share == 0 && false {"),
    ("borrowers-hold-nothing", LIVENESS,
     "                    .insert(narrow(borrower)?);", "                    .insert(narrow(borrower)? * 0);"),
    ("lend-is-not-a-use", LIVENESS,
     "                    .insert(narrow(borrower)?);\n                events.push(access(0, phase.id, AccessKind::Read));",
     "                    .insert(narrow(borrower)?);"),
    ("return-is-not-a-use", LIVENESS,
     "                events.push(access(0, phases.current(generation)?.id, AccessKind::Read));",
     "                let _ = generation;"),
    ("destroy-is-not-lowered", LIVENESS,
     "            LivenessFact::Destroy { task, generation } => events.push(ConcurrentEvent::Destroy {",
     "            LivenessFact::Destroy { .. } if true => {}\n"
     "            LivenessFact::Destroy { task, generation } => events.push(ConcurrentEvent::Destroy {"),
    # This card's.
    ("borrower-older-than-the-write", LIVENESS,
     "&& !unordered.contains(&(generation, borrower))",
     "&& (true || !unordered.contains(&(generation, borrower)))"),
    ("creation-is-not-a-payload-write", LIVENESS,
     "                }\n                unordered.extend(spawned.iter().map(|&task| (generation, task)));",
     "                }"),
    ("write-is-not-an-ordering-point", LIVENESS,
     "            LivenessFact::Write { generation } => {\n                unordered.extend(spawned.iter().map(|&task| (generation, task)));",
     "            LivenessFact::Write { generation } => {\n                let _ = generation;"),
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
     "match phases.lent.get(&(task, generation)) {",
     "match phases.lent.get(&(task, generation)).filter(|_| false) {"),
    ("phase-takes-a-later-generations-number", LIVENESS,
     "phases.last = phases.last.max(narrow(generation)?);",
     "phases.last = phases.last.max(1);\n            narrow(generation)?;"),
    ("phase-numbers-wrap", LIVENESS,
     ".checked_add(1)\n            .ok_or(LivenessRefusal::IdentityOutOfRange)?;",
     ".wrapping_add(1);"),
    ("source-write-dropped", LIVENESS,
     "self.path.facts.push(LivenessFact::Write { generation });", "let _ = generation;"),
    ("observed-worker-write-taken-as-the-roots", LIVENESS,
     "            ObservedEvent::Written {\n                task: ROOT_TASK,\n                buffer,\n                ..\n            }",
     "            ObservedEvent::Written { buffer, .. }"),
    ("observed-write-skipped", LIVENESS,
     "            ObservedEvent::AllocationFailed { .. } | ObservedEvent::CreationFailed { .. } => {",
     "            ObservedEvent::Written { task: ROOT_TASK, .. }\n"
     "            | ObservedEvent::AllocationFailed { .. }\n"
     "            | ObservedEvent::CreationFailed { .. } => {"),
]
# The skipping arm must come first to be the one taken.
EXTRA = {
    "observed-write-skipped": (
        "            ObservedEvent::Written {\n                task: ROOT_TASK,\n                buffer,\n                ..\n            }",
        "            ObservedEvent::Written {\n                task: ROOT_TASK,\n                buffer,\n                ..\n            } if *buffer == u64::MAX",
    ),
}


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
        edits = [(old, new)] + ([EXTRA[name]] if name in EXTRA else [])
        for before, after in edits:
            if text.count(before) != 1:
                raise SystemExit(f"{name}: anchor occurs {text.count(before)} times")
            text = text.replace(before, after)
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
