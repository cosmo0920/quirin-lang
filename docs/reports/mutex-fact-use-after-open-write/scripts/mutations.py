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
"""Mutation check for MUTEX-FACT-USE-AFTER-OPEN-WRITE.

Each mutation undoes one part of the rule, on one side. A Rust one must fail a test
of TESTS; a Lean one must fail the build of the modules or their vectors. A Rust
mutant that does not compile is INVALID, not caught. Bytes are restored and compared,
and a green baseline of both sides runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CHECKER = "crates/qcore-core/src/mutex_invariant.rs"
MODEL = "proof/QCore/MutexInvariant.lean"
TRACE = "proof/QCore/SourceMutexTrace.lean"
TESTS = [["-p", "qcore-core", "--lib", "--", "mutex_invariant::"],
         ["-p", "qcore-frontend", "--test", "source_mutex"],
         ["-p", "qcore-compiler", "--test", "source_mutex_trace_vectors"]]
MODULES = ["QCore.TaskMutexAdmission", "QCore.Vectors.SourceMutexTraceVectors"]
ON_WRITE = "        self.end_facts(live, &[write]);\n"

# name, side, [(file, old, new)]
MUTATIONS = [
    ("checker_ends_no_fact_at_the_write", "rust", [(CHECKER, ON_WRITE, "")]),
    ("checker_ends_every_fact_at_a_write", "rust",
     [(CHECKER, "!writes.iter().any(|write| write.overlaps(*footprint))", "writes.is_empty()")]),
    ("checker_keeps_a_later_fact_at_the_close", "rust",
     [(CHECKER, "        self.end_facts(live, &writes);\n", "        drop(writes);\n")]),
    ("checker_ends_the_fact_of_the_guard_only", "rust",
     [(CHECKER, "                live.remove(fact);\n", "                let _ = &live;\n")]),
    ("model_ends_no_fact_at_the_write", "lean",
     [(MODEL, "facts := if kind == .write then [] else g.facts", "facts := g.facts")]),
    ("model_ends_the_facts_at_a_read", "lean",
     [(MODEL, "facts := if kind == .write then [] else g.facts", "facts := []")]),
    ("model_keeps_the_facts_at_a_growth", "lean",
     [(MODEL, "then { r with wroteWhileOpen := true, facts := [] } else r)\n    holdings",
       "then { r with wroteWhileOpen := true } else r)\n    holdings")]),
    ("rule_keeps_the_facts_at_a_write", "lean",
     [(TRACE, "wrote := true, established := [] }", "wrote := true }")]),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    failed, compiled = [], True
    for test in TESTS:
        extra = [] if "--" in test else ["--"]
        run = subprocess.run([sys.executable, "scripts/gate_slot.py", "build", "--", "cargo",
                              "test", *config, "--no-fail-fast", *test, *extra,
                              "--test-threads", "4"], cwd=ROOT, capture_output=True, text=True)
        text = run.stdout + run.stderr
        compiled &= bool(re.search(r"^running [1-9]\d* tests?", text, re.M))
        found = re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)
        assert bool(run.returncode) == bool(found) or not compiled, text[-3000:]
        failed += found
    return bool(failed), compiled, ", ".join(sorted(failed))


def lean():
    run = subprocess.run(["lake", "build", *MODULES], cwd=ROOT / "proof", capture_output=True,
                         text=True)
    found = sorted(set(re.findall(r"error: (QCore/\S+?:\d+):", run.stdout + run.stderr)))
    return bool(run.returncode), True, ", ".join(found[:4])


def main():
    chosen, bad = sys.argv[1:], 0
    sides = {"rust": rust, "lean": lean}
    for name, side, edits in MUTATIONS:
        if chosen and name not in chosen:
            continue
        before = {path: (ROOT / path).read_bytes() for path, _, _ in edits}
        try:
            for path, old, new in edits:
                text = (ROOT / path).read_text()
                assert text.count(old) == 1, (name, text.count(old))
                (ROOT / path).write_text(text.replace(old, new))
            failed, valid, detail = sides[side]()
        finally:
            for path, data in before.items():
                (ROOT / path).write_bytes(data)
        assert all((ROOT / path).read_bytes() == data for path, data in before.items())
        verdict = "INVALID" if not valid else "caught" if failed else "SURVIVED"
        bad += verdict != "caught"
        print(f"{verdict:8} {name}: {detail}", flush=True)
    for side, check in sides.items():
        failed, valid, detail = check()
        print(f"baseline {side}: {'green' if valid and not failed else 'RED'} {detail}", flush=True)
        bad += failed or not valid
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
