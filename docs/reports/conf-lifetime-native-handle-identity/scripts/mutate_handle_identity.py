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
"""Mutate each part of the handle-named emission and require a test to fail.

Run from the repository root. Every mutation replaces one exact text, runs the
native generation-liveness tests, and restores the file by rewriting its bytes.
The unmutated tree must pass before the first and after the last mutation.
"""

from __future__ import annotations

from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[4]
EMITTER = ROOT / "crates/qcore-core/src/task_c_emit.rs"
TESTS = (
    ["cargo", "test", "-q", "-p", "qcore-compiler", "--test", "generation_liveness_source",
     "--", "--test-threads", "2"],
    ["cargo", "test", "-q", "-p", "qcore-compiler", "--test", "nested_task_workers",
     "naming_uses_by_handle", "--", "--test-threads", "2"],
)
MUTATIONS = [
    ("claim-does-not-select-the-emission",
     "    emit(checked, sites, handles)\n", "    emit(checked, sites, handles && false)\n"),
    ("operation-logs-the-object-first-and-only",
     "text.push_str(&line.replacen(OBJECT, \"given\", 1));", "text.push_str(line);"),
    ("object-event-dropped",
     "write!(text, \"    if ({OBJECT} != given) {}\", line.trim_start()).unwrap();", ""),
    ("object-event-always",
     "\"    if ({OBJECT} != given) {}\"", "\"    if ({OBJECT} != given || 1) {}\""),
    ("lending-line-names-the-object",
     "let given = format!(\"s_{slot}.value.generation\");", "let given = object.clone();"),
    ("generation-not-set-at-creation",
     "s_{value_slot}.value.generation = s_{value_slot}.value.buffer->generation;",
     "(void)s_{value_slot}.value.buffer->generation;"),
    ("lease-loses-its-generation",
     "tail.replacen(\"UINT64_C(0)\", &format!(\"s_{slot}.value.generation\"), 1)", "tail"),
    ("result-names-no-generation",
     ".replace(\"].buffer->generation\", \"].generation\")",
     ".replace(\"].buffer->generation\", \"].generation + 1\")"),
]


def outcome() -> str:
    """`pass`, `caught: <failing tests>` or `build error`."""
    for command in TESTS:
        run = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
        if run.returncode == 0:
            continue
        failed = sorted({line.split()[1] for line in run.stdout.splitlines()
                         if line.startswith("---- ") and line.endswith(" stdout ----")})
        return f"caught: {', '.join(failed)}" if failed else "build error"
    return "pass"


def main() -> int:
    result = outcome()
    print(f"unmutated: {result}", flush=True)
    if result != "pass":
        return 1
    original = EMITTER.read_bytes()
    text = original.decode()
    bad = 0
    for name, old, new in MUTATIONS:
        if text.count(old) != 1:
            raise SystemExit(f"{name}: anchor occurs {text.count(old)} times")
        try:
            EMITTER.write_bytes(text.replace(old, new).encode())
            result = outcome()
        finally:
            EMITTER.write_bytes(original)
        if EMITTER.read_bytes() != original:
            raise SystemExit(f"{name}: restore failed")
        bad += not result.startswith("caught")
        print(f"{name}: {result}", flush=True)
    result = outcome()
    print(f"unmutated: {result}", flush=True)
    return int(bad > 0 or result != "pass")


if __name__ == "__main__":
    sys.exit(main())
