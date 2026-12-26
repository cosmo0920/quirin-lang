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
"""Mutation check for the theorem and vectors of MUTEX-SOURCE-TRACE-FRAGMENT.

Each mutation is one wrong lowering or one wrong check. The Rust ones must fail
`compiled_mutex_route_matches_the_lean_lowering`. The Lean ones change a
definition: the theorem's proof and the generated vector theorems are run
separately, and both results are printed. A Rust mutant that does not compile is
reported as invalid, not as caught. Files are restored by rewriting their bytes,
and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
FRONTEND = "crates/qcore-frontend/src/source_mutex.rs"
CHECKER = "crates/qcore-core/src/mutex_invariant.rs"
LEAN = "proof/QCore/SourceMutexTrace.lean"

# name, side, file, old, new
MUTATIONS = [
    ("lowering_a_write_keeps_the_region_read_only", "rust", FRONTEND,
     """    if kind == AccessKind::Write {
        state.invalidate_open_regions();
    }
""", ""),
    ("lowering_unchanged_becomes_declared", "rust", FRONTEND,
     """                InvariantWitness::NoWriteOccurred
            } else {""",
     """                InvariantWitness::Declared { invariant: 1 }
            } else {"""),
    ("lowering_a_child_acts_as_its_parent", "rust", FRONTEND,
     """    let child_frame = Frame {
        task: child,""",
     """    let child_frame = Frame {
        task: frame.task,"""),
    ("lowering_a_raise_is_a_normal_exit", "rust", FRONTEND,
     """            MutexInvariantEvent::ErrorExit {
                task: frame.task,
                guard,
                exit,
            },""",
     """            MutexInvariantEvent::Unlock {
                task: frame.task,
                guard: guard + 0 * exit,
            },"""),
    ("checker_writes_under_a_closed_invariant", "rust", CHECKER,
     "if writes(*kind) && state.phase != InvariantPhase::Open {",
     "if false && writes(*kind) && state.phase != InvariantPhase::Open {"),
    ("checker_unlocks_with_a_live_borrow", "rust", CHECKER,
     "if let Some(borrow) = state.borrows.iter().next().copied() {",
     "if let Some(borrow) = state.borrows.iter().next().copied().filter(|_| false) {"),
    ("lean_rule_admits_a_closed_write", "lean", LEAN,
     "  | .touch .write => σ.region.isSome\n", ""),
    ("lean_rule_ignores_a_live_borrow", "lean", LEAN,
     "σ.region.isNone && σ.live.isEmpty", "σ.region.isNone"),
    ("lean_write_keeps_the_region_read_only", "lean", LEAN,
     "| .touch .write => some (σ.spoil,", "| .touch .write => some (σ,"),
    ("lean_worker_acts_as_the_entry", "lean", LEAN,
     "match lowerItems bytes n.task { n with", "match lowerItems bytes 0 { n with"),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run(["cargo", "test", *config, "-p", "qcore-compiler", "--test",
                          "source_mutex_trace_vectors"], cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    found = re.search(r"(\d+ of \d+ rows differ[^;]*; first:\n[^:]*)", text) or \
        re.search(r"panicked at ([^\n]*\n[^\n]*)", text)
    detail = found[1].replace("\n", " ")[:300] if found else ""
    return run.returncode, "running 1 test" in text, detail


def check_lean(text):
    scratch = ROOT / "private/mutation-vectors.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(text)
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    return run.returncode, run.stdout + run.stderr


def lean():
    """The module's own proofs, then its definitions with the vectors only."""
    source = (ROOT / LEAN).read_text()
    vectors = (ROOT / "proof/QCore/Vectors/SourceMutexTraceVectors.lean").read_text()
    # Everything up to the named programs, whose `decide`s are vectors too.
    proofs, _ = check_lean(source[:source.index("/-! ## Named programs -/")]
                           + "end QCore.SourceMutexTrace\n")
    cut = source.index("/-! ## The checker states a lowered trace passes through -/")
    code, text = check_lean(source[:cut] + "end QCore.SourceMutexTrace\n"
                            "namespace QCore.Vectors.SourceMutexTraceVectors\n"
                            "open QCore QCore.SourceMutexTrace\n"
                            + vectors.split("open QCore.SourceMutexTrace\n", 1)[1])
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition", text))
    others = len(re.findall(r"error", text)) - failed
    detail = f"proof exit {proofs}; {failed} vector theorems false"
    # A mutant the proof or the vectors alone reject is visible in the detail.
    return proofs or code, others == 0, detail


def main():
    chosen = sys.argv[1:]
    survived = 0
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
        print(f"{verdict:8} {name}: exit {code}; {detail}", flush=True)
    for side, run in (("rust", rust), ("lean", lean)):
        code, _, detail = run()
        print(f"baseline {side}: exit {code}; {detail}", flush=True)
        survived += code != 0
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
