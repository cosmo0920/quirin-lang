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
"""Mutate each check of card CONF-LIFETIME-SOURCE-LOWERING and require a test to fail.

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
EXECUTION = "crates/qcore-core/src/task_execution.rs"
TESTS = (
    ["cargo", "test", "-q", "-p", "qcore-core", "--lib", "generation_liveness"],
    ["cargo", "test", "-q", "-p", "qcore-compiler", "--test", "generation_liveness_source"],
)
MUTATIONS = [
    ("identity-created-twice", LIVENESS,
     "if !created.insert(generation) {", "if !created.insert(generation) && false {"),
    ("use-before-creation", LIVENESS,
     "&& !created.contains(&generation)", "&& !created.contains(&generation) && false"),
    ("lend-to-unspawned", LIVENESS,
     "spawned.contains(&borrower)\n                    && ", "(true || spawned.contains(&borrower))\n                    && "),
    ("lend-after-join", LIVENESS,
     "&& !joined.contains(&borrower)", "&& (true || !joined.contains(&borrower))"),
    ("lend-after-act", LIVENESS,
     "&& !acted.contains(&borrower)", "&& (true || !acted.contains(&borrower))"),
    ("return-before-join", LIVENESS,
     "} => joined.contains(&borrower) && lent", "} => (true || joined.contains(&borrower)) && lent"),
    ("return-never-lent", LIVENESS,
     "&& lent.contains(&(generation, borrower))", "&& (true || lent.contains(&(generation, borrower)))"),
    ("undestroyed-generation", LIVENESS,
     ".find(|resource| !certificate", ".find(|resource| false && !certificate"),
    ("identity-truncated", LIVENESS,
     "u32::try_from(value).map_err(|_| LivenessRefusal::IdentityOutOfRange)", "Ok(value as u32)"),
    ("zero-share", LIVENESS, "if share == 0 {", "if share == 0 && false {"),
    ("lend-and-return-are-not-uses", LIVENESS,
     "                read(ROOT_TASK, generation)?\n", "                let _ = generation;\n                continue\n"),
    ("borrowers-hold-nothing", LIVENESS,
     "                    .insert(narrow(borrower)?);", "                    .insert(narrow(borrower)? * 0);"),
    ("destroy-is-not-lowered", LIVENESS,
     "LivenessFact::Destroy { task, generation } => ConcurrentEvent::Destroy {",
     "LivenessFact::Destroy { .. } if true => continue,\n            LivenessFact::Destroy { task, generation } => ConcurrentEvent::Destroy {"),
    ("allocation-failure-path-skipped", LIVENESS,
     "failed.path.choices.push(PathChoice::Allocation(false));",
     "failed.path.choices.push(PathChoice::Allocation(true));"),
    ("creation-failure-path-skipped", LIVENESS,
     "                    return Err(outside(\"rebound handle slot\"));\n                }\n                pending.extend([failed, walk]);",
     "                    return Err(outside(\"rebound handle slot\"));\n                }\n                let _ = failed;\n                pending.extend([walk]);"),
    ("worker-reads-dropped", LIVENESS,
     ".extend(reads.into_iter().map(", ".extend(reads.into_iter().take(0).map("),
    ("path-bound", LIVENESS,
     "finished.len() + pending.len() >= MAX_PATHS", "finished.len() + pending.len() >= MAX_PATHS * 100"),
    ("observed-write-skipped", LIVENESS,
     "            | ObservedEvent::Written { .. }\n            | ObservedEvent::JoinFailed",
     "            | ObservedEvent::JoinFailed"
     ),
    ("observed-run-on-any-path", LIVENESS,
     ".find(|checked| projections(&checked.path.facts) == observed)",
     ".find(|checked| projections(&checked.path.facts) == observed || true)"),
    ("obligation-not-run", EXECUTION,
     "let generation_liveness = generation_liveness_obligation(module)?;",
     "let generation_liveness = GenerationLiveness::NotClaimed(\n            crate::generation_liveness::ShapeBoundary::NoGeneration,\n        );"),
    ("obligation-swallows-a-refusal", EXECUTION,
     "        vec![problem(module.entry, span, refused.refusal.to_string())]\n    })\n}",
     "        vec![problem(module.entry, span, refused.refusal.to_string())]\n    })\n"
     "    .or(Ok(GenerationLiveness::NotClaimed(\n        crate::generation_liveness::ShapeBoundary::NoGeneration,\n    )))\n}"),
]
# Removing the refusing arm needs an accepting one, or the match is not total.
EXTRA = {
    "observed-write-skipped": (
        "ObservedEvent::AllocationFailed { .. } | ObservedEvent::CreationFailed { .. } => {",
        "ObservedEvent::Written { .. }\n            | ObservedEvent::AllocationFailed { .. }\n"
        "            | ObservedEvent::CreationFailed { .. } => {",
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
