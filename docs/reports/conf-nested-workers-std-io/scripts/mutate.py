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
"""Mutate each new check of this card; the controls must catch it.

Run from the repository root, through the toolchain environment; each suite takes
its own build slot. Each mutation edits one source file, runs the controls and restores the
file's bytes; a green baseline runs last. Writes mutations.log.
"""
from pathlib import Path
import re
import subprocess
import sys

RELATION = "crates/qcore-core/src/obs_reordering.rs"
COMPOSED = "crates/qcore-core/src/composed_tasks.rs"
REFERENCE = "crates/qcore-core/src/task_execution/reference.rs"
MUTATIONS = [
    ("observed-order-not-checked", RELATION,
     "            self.creator_order(&declared_positions[range.clone()])?;\n", ""),
    ("declared-order-not-checked", RELATION,
     "        declared.creator_order(&positions)?;\n", ""),
    ("creators-not-compared", RELATION,
     "a.creator == b.creator && a.closes < b.opens", "a.closes < b.opens"),
    ("join-step-counted-as-after", RELATION,
     "a.closes < b.opens", "a.closes <= b.opens"),
    ("strictness-ignores-addresses", RELATION,
     "|| precedes(&self.addresses[first], &self.addresses[second])", ""),
    ("chain-stops-at-the-writer", COMPOSED,
     "while let Some(collect) = self.nested_collect(task) {",
     "while let Some(collect) = self.nested_collect(task).filter(|_| false) {"),
    ("chain-stops-at-one-creator", COMPOSED,
     "            task = collect.creator;\n        }",
     "            task = collect.creator;\n            if address.len() == 2 {\n                break;\n            }\n        }"),
    ("replayed-creation-opens-a-window", COMPOSED,
     "&& self.nested_collect(*task).is_none()", "&& *task > 0"),
    ("unreached-spawner-counts", COMPOSED,
     "let mut pending = vec![module.entry];",
     "let mut pending: Vec<FunctionId> = module.functions.keys().copied().collect();"),
    ("creation-is-no-step", REFERENCE,
     "let opened = self.next_step(task);", "let opened = 0;"),
    ("join-is-no-step", REFERENCE,
     "let collected = self.next_step(task);", "let collected = u64::MAX;"),
]
SLOT = [sys.executable, "scripts/gate_slot.py", "build", "--"]
SUITES = [
    ["cargo", "test", "-p", "qcore-core", "--lib", "--",
     "obs_reordering", "composed_tasks", "--test-threads", "2"],
    ["cargo", "test", "-p", "qcore-compiler", "--test", "obs_reordering",
     "--test", "nested_task_workers", "--no-fail-fast", "--",
     "--test-threads", "2", "nested"],
]


def suite() -> tuple[int, str]:
    code, failed = 0, set()
    for command in SUITES:
        run = subprocess.run(SLOT + command, capture_output=True, text=True, check=False)
        text = run.stdout + run.stderr
        if "test result:" not in text:
            return run.returncode or 1, "DID NOT BUILD"
        code = code or run.returncode
        failed |= set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M))
        # Warnings between a test's name and its verdict split the line.
        failed |= set(re.findall(r"^    ([a-z_:0-9]+)$", text, re.M))
    return code, ", ".join(sorted(failed))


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
