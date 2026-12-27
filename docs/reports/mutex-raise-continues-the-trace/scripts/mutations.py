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

"""Mutation check for MUTEX-RAISE-CONTINUES-THE-TRACE.

One wrong rule at a time. A Rust mutant runs three suites, and the output says
which of them failed; a Lean mutant runs the proofs and the vector theorems
separately, through the harness of MUTEX-SOURCE-TRACE-FRAGMENT. A mutant that
does not compile is INVALID, not caught. Bytes are restored and compared, and a
green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import importlib.util
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
FRONTEND = "crates/qcore-frontend/src/source_mutex.rs"
LEAN = "proof/QCore/SourceMutexTrace.lean"
SUITES = [("qcore-frontend", "source_mutex"), ("qcore-compiler", "source_mutex_trace_vectors"),
          ("qcore-compiler", "checked_mutex_guards")]
CHECK = "if let Some(error) = state.raised.get(&frame.task) {"

# name, side, file, old, new
MUTATIONS = [
    ("route_has_no_refusal", "rust", FRONTEND, CHECK,
     "if let Some(error) = state.raised.get(&frame.task).filter(|_| false) {"),
    ("route_refuses_in_the_entry_only", "rust", FRONTEND, CHECK,
     "if let Some(error) = state.raised.get(&ROOT_TASK) {"),
    ("route_forgets_the_enclosing_section", "rust", FRONTEND, CHECK,
     "if let Some(error) = state.raised.get(&frame.task).filter(|_| frame.section.is_none()) {"),
    ("route_forgets_the_task_body", "rust", FRONTEND, CHECK,
     "if let Some(error) = state.raised.get(&frame.task).filter(|_| frame.section.is_some()) {"),
    ("route_ends_every_task_at_a_raise", "rust", FRONTEND, CHECK,
     "if let Some(error) = state.raised.values().next() {"),
    ("route_skips_the_enclosing_unlock", "rust", FRONTEND,
     """        None => state.push(
            Span {
                start: body.span.end.saturating_sub(1),""",
     """        None if state.raised.contains_key(&frame.task) => {}
        None => state.push(
            Span {
                start: body.span.end.saturating_sub(1),"""),
    ("lean_entry_has_no_refusal", "lean", LEAN,
     "          if stmt.raises && !rest.isEmpty then none else\n", ""),
    ("lean_worker_has_no_refusal", "lean", LEAN,
     "          if item.raises && !rest.isEmpty then none else\n", ""),
    ("lean_worker_raise_ends_the_entry", "lean", LEAN,
     "  | .worker _ _ => false\n", "  | .worker _ body => body.any Item.raises\n"),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    failed, valid = [], True
    for package, suite in SUITES:
        run = subprocess.run(["cargo", "test", *config, "-p", package, "--test", suite],
                             cwd=ROOT, capture_output=True, text=True)
        valid &= "test result:" in run.stdout
        if run.returncode:
            names = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", run.stdout, re.M)))
            rows = re.search(r"(\d+ of \d+ rows differ)", run.stdout + run.stderr)
            failed.append(f"{suite}: {', '.join(names)}" + (f" ({rows[1]})" if rows else ""))
    return len(failed), valid, "; ".join(failed)


def lean():
    path = ROOT / "docs/reports/mutex-source-trace-fragment/scripts/mutations.py"
    spec = importlib.util.spec_from_file_location("fragment_mutations", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module.lean()


def main():
    chosen, survived = sys.argv[1:], 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, name
        try:
            file.write_bytes(text.replace(old, new).encode())
            code, valid, detail = (rust if side == "rust" else lean)()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        survived += verdict != "caught"
        print(f"{verdict:8} {name}: {detail}", flush=True)
    for side, run in (("rust", rust), ("lean", lean)):
        code, valid, detail = run()
        print(f"baseline {side}: {'green' if valid and not code else 'RED'}; {detail}", flush=True)
        survived += bool(code) or not valid
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
