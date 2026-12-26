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
"""Mutate each new check or rewrite of this card; the controls must catch it.

Run from the repository root, through the toolchain environment and one build
slot. Each mutation edits one source file, runs the nested-worker suite and
restores the file's bytes; a green baseline runs last. Writes mutations.log.
"""
from pathlib import Path
import re
import subprocess
import sys

EMIT = "crates/qcore-core/src/task_c_emit.rs"
CHECK = "crates/qcore-core/src/task_execution.rs"
REFERENCE = "crates/qcore-core/src/task_execution/reference.rs"
MUTATIONS = [
    ("typed-event-queue-not-rewritten", EMIT,
     "nested_runtime(&fragment.text, !payloads.is_empty())",
     "nested_runtime(&fragment.text, false)"),
    ("typed-event-logged-as-the-roots", EMIT,
     '"    qcore_buffer_log_event(context, context->identity, event);\n",\n        );\n    }',
     '"    qcore_buffer_log_event(context, 0, event);\n",\n        );\n    }'),
    ("queued-value-truncated-to-i32", EMIT,
     "            event.value, event.name);",
     "            (int64_t)(int32_t)event.value, event.name);"),
    ("capacity-ignores-record-leaves", EMIT,
     "arguments + record_leaves + 2", "arguments + 2"),
    ("stack-cells-admitted", CHECK,
     "!stack_cells && !raw_pointers", "!raw_pointers"),
    ("raw-pointers-admitted", CHECK,
     "!stack_cells && !raw_pointers", "!stack_cells"),
    ("raw-pointer-instruction-not-seen", CHECK,
     "found.1 |= matches!(instruction.kind, TaskInstructionKind::TakeRawPtr { .. });", ""),
    ("creation-failure-jumps-the-queue", REFERENCE,
     "self.buffer_event(task, TaskEvent::CreateFailed { worker: *worker });",
     "self.events.push(TaskEvent::CreateFailed { worker: *worker });"),
]
SUITE = ["cargo", "test", "-p", "qcore-compiler", "--test", "nested_task_workers"]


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
