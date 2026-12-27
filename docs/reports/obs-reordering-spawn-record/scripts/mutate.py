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
PROOF = "proof/QCore/NestedObsReordering.lean"
MUTATIONS = [
    ("creation-record-is-a-barrier-again", COMPOSED,
     "                live.insert(*task);\n", "",
     "                text.trim_end_matches('\\n').to_owned(),\n"
     "                Address::new(),\n            );\n",
     "                text.trim_end_matches('\\n').to_owned(),\n"
     "                Address::new(),\n            );\n"
     "            if let TaskEvent::Spawn { task, .. } = event\n"
     "                && self.nested_collect(*task).is_none()\n"
     "            {\n                live.insert(*task);\n            }\n"),
    ("root-steps-not-attached", COMPOSED,
     "        for record in &mut records {\n",
     "        for record in records.iter_mut().take(0) {\n"),
    ("creation-is-no-root-step", COMPOSED,
     "                root_step += 1;\n                children.insert(",
     "                children.insert("),
    ("record-counted-before-its-creation", COMPOSED,
     "children.insert(*task, (root_step, u64::MAX));",
     "children.insert(*task, (root_step + 2, u64::MAX));"),
    ("join-step-not-recorded", COMPOSED,
     "                        *joined = root_step;\n", "                        let _ = joined;\n"),
    ("join-counted-at-the-creation", COMPOSED,
     "children.insert(*task, (root_step, u64::MAX));",
     "children.insert(*task, (root_step, root_step));"),
    ("nested-creation-opens-a-root-life", COMPOSED,
     "&& self.nested_collect(*task).is_none()", "&& *task > 0"),
    ("topmost-taken-as-the-writer", COMPOSED,
     "record.address.last())", "record.address.first())"),
    ("root-record-is-no-point", COMPOSED,
     "                    opens: *root_step,\n", "                    opens: 0,\n"),
    ("windows-not-separated", COMPOSED,
     "            if barrier {\n                *window += 1;\n            }\n        };",
     "        };"),
    ("observed-order-not-checked", RELATION,
     "            self.creator_order(&declared_positions[range.clone()])?;\n", ""),
    ("step-equality-counts-as-order", RELATION,
     "a.closes < b.opens", "a.closes <= b.opens"),
    ("creators-not-compared", RELATION,
     "a.creator == b.creator && a.closes < b.opens", "a.closes < b.opens"),
    ("root-steps-ignored-by-the-order", RELATION,
     "a.creator == b.creator && a.closes < b.opens",
     "a.creator != 0 && a.creator == b.creator && a.closes < b.opens"),
]
# The Lean model, checked by the module's own build and audit.
LEAN_MUTATIONS = [
    ("lean-root-dropped-from-the-chain", PROOF,
     "    if t = 0 then []", "    if t = 0 ∨ f.creator t = 0 then []"),
    ("lean-precedes-ignores-the-root", PROOF,
     "a.creator == b.creator && decide (a.closes < b.opens)",
     "a.creator != 0 && a.creator == b.creator && decide (a.closes < b.opens)"),
    ("lean-step-equality-counts-as-order", PROOF,
     "decide (a.closes < b.opens)", "decide (a.closes ≤ b.opens)"),
    ("lean-creation-logged-at-the-creation", PROOF,
     "if k = 0 then 0 else if k = 1 then log else 200",
     "if k = 0 then 0 else if k = 1 then 1 else 200"),
]
SLOT = [sys.executable, "scripts/gate_slot.py", "build", "--"]
LEAN = [sys.executable, "scripts/gate_slot.py", "lean", "--",
        sys.executable, "scripts/gate_lean.py", "--module", "QCore.NestedObsReordering",
        "--audit", "AuditNestedObsReordering.lean", "--jobs", "2"]
SUITES = [
    ["cargo", "test", "-p", "qcore-core", "--lib", "--",
     "obs_reordering", "composed_tasks", "--test-threads", "2"],
    ["cargo", "test", "-p", "qcore-compiler", "--test", "obs_reordering", "--",
     "--test-threads", "2"],
    ["cargo", "test", "-p", "qcore-compiler", "--test", "nested_task_workers", "--",
     "--test-threads", "2", "nested_line_order_vectors_match_lean"],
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


def lean() -> tuple[int, str]:
    run = subprocess.run(LEAN, capture_output=True, text=True, check=False)
    text = run.stdout + run.stderr
    lines = {int(n) for n in re.findall(r"NestedObsReordering\.lean:(\d+):\d+", text)}
    source = Path(PROOF).read_text().splitlines()
    failed = set()
    for number in lines:
        for line in reversed(source[:number]):
            if found := re.match(r"(?:theorem|def) (\S+)", line):
                failed.add(found[1])
                break
    return run.returncode, ", ".join(sorted(failed))


def main() -> int:
    lines, survivors = [], 0
    rows = [(row, suite) for row in MUTATIONS] + [(row, lean) for row in LEAN_MUTATIONS]
    for (name, path, *edits), check in rows:
        file = Path(path)
        original = file.read_bytes()
        text = original.decode()
        for old, new in zip(edits[::2], edits[1::2], strict=True):
            assert text.count(old) == 1, (name, text.count(old))
            text = text.replace(old, new)
        try:
            file.write_bytes(text.encode())
            code, failed = check()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        caught = code != 0 and failed not in ("", "DID NOT BUILD")
        survivors += not caught
        lines.append(f"{name}: {'caught' if caught else 'SURVIVED'} (exit {code}) by {failed}")
        print(lines[-1], flush=True)
    code, failed = suite()
    proof, unproved = lean()
    lines.append(f"baseline after the last restore: tests exit {code} {failed}".rstrip()
                 + f", Lean exit {proof} {unproved}".rstrip())
    print(lines[-1], flush=True)
    log = Path(__file__).resolve().parents[1] / "mutations.log"
    log.write_text("\n".join(lines) + "\n")
    return 1 if survivors or code or proof else 0


if __name__ == "__main__":
    sys.exit(main())
