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
"""Mutate the rule and the discovery this card relies on; its controls must catch it.

Run from the repository root, through the toolchain environment and one build
slot. Each mutation edits one source file, runs the nested-worker suite and
restores the file's bytes; a green baseline runs last. Writes mutations.log.
"""
from pathlib import Path
import re
import subprocess
import sys

ROUTE = "crates/qcore-frontend/src/source_tasks.rs"
ASK = "if !spawned_worker_may_spawn(nested, closure_workers.contains(worker))"
MUTATIONS = [
    ("a-closure-may-spawn", ROUTE, "    nested_route && !closure\n", "    nested_route\n"),
    ("a-leaf-route-admits-nested-workers", ROUTE,
     "    nested_route && !closure\n", "    !closure\n"),
    ("the-route-does-not-ask-about-closures", ROUTE, ASK,
     "if !spawned_worker_may_spawn(nested, closure_workers.contains(worker) && false)"),
    ("a-workers-closure-is-refused-again", ROUTE, ASK,
     "let spawns_closure = *worker != entry.0 as usize\n"
     "            && functions[worker].blocks.values().any(|block| matches!(block.terminator.kind,\n"
     "                TaskTerminatorKind::TrySpawn { worker: inner, .. } if closure_workers.contains(&inner)));\n"
     "        if (spawns_closure || !spawned_worker_may_spawn(nested, closure_workers.contains(worker)))"),
    ("only-the-entrys-sites-are-discovered", ROUTE,
     "if spawned.is_empty() {", "if spawned.is_empty() || id != entry {"),
    ("a-refused-site-decides-nothing-and-passes-on", ROUTE,
     "&& spawned.iter().any(|id| undecided(&signatures, id))",
     "&& false && spawned.iter().any(|id| undecided(&signatures, id))"),
    ("a-read-capture-is-typed-as-its-place", ROUTE,
     "                        Scalar::ReadLoan(payload)\n                    }\n"
     "                    (SourceCaptureMode::Read",
     "                        Scalar::OwnedBuffer(payload)\n                    }\n"
     "                    (SourceCaptureMode::Read"),
    ("a-cell-capture-is-typed-as-its-place", ROUTE,
     "                        Scalar::StackBorrow(payload)\n                    }\n"
     "                    (SourceCaptureMode::LendWrite",
     "                        Scalar::StackLocal(payload)\n                    }\n"
     "                    (SourceCaptureMode::LendWrite"),
    ("a-lend-capture-is-typed-as-its-place", ROUTE,
     "                        Scalar::WriteLease(payload)\n                    }\n"
     "                    _ => scalar,",
     "                        Scalar::OwnedBuffer(payload)\n                    }\n"
     "                    _ => scalar,"),
]
SUITE = ["cargo", "test", "--no-fail-fast", "-p", "qcore-compiler",
         "--test", "nested_task_workers", "--test", "obs_reordering", "--", "--test-threads", "2"]


def suite() -> tuple[int, str]:
    run = subprocess.run(SUITE, capture_output=True, text=True, check=False)
    text = run.stdout + run.stderr
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))
    ran = "test result:" in text
    return run.returncode, ", ".join(failed) if ran else "DID NOT BUILD"


def main() -> int:
    lines, survivors = [], 0
    for name, path, old, new in MUTATIONS:
        file = Path(path)
        original = file.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, (name, text.count(old))
        try:
            file.write_bytes(text.replace(old, new).encode())
            code, failed = suite()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        caught = code != 0 and failed != "DID NOT BUILD" and failed != ""
        survivors += not caught
        lines.append(f"{name}: {'caught' if caught else 'SURVIVED'} (exit {code}) by {failed}")
        print(lines[-1], flush=True)
    code, failed = suite()
    lines.append(f"baseline after the last restore: exit {code} {failed}".rstrip())
    print(lines[-1], flush=True)
    log = Path(__file__).resolve().parents[1] / "mutations.log"
    log.write_text("\n".join(lines) + "\n")
    return 1 if survivors or code else 0


if __name__ == "__main__":
    sys.exit(main())
