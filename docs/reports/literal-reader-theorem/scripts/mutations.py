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

"""Mutation check for LITERAL-READER-THEOREM.

Each mutation is one wrong reader or renderer. A Rust one must fail
`r07_signed_literal_routes`; a Lean one must fail the build of the two vector
modules (a proof or a vector theorem). Files are restored by rewriting their
bytes and a green baseline runs last. A mutant that does not compile as Rust is
INVALID, not caught.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
TASKS = "crates/qcore-frontend/src/source_tasks.rs"
EXTERN = "crates/qcore-frontend/src/source_extern.rs"
VALUES = "crates/qcore-core/src/scalar_values.rs"
TYPES = "crates/qcore-core/src/scalar_types.rs"
TASK_C = "crates/qcore-core/src/task_c_emit.rs"
READER = "proof/QCore/LiteralReader.lean"
RENDERING = "proof/QCore/LiteralRendering.lean"

# name, side, file, old, new
MUTATIONS = [
    ("task_reader_drops_the_sign", "rust", TASKS, "] => -text.parse::<i128>().ok()?,",
     "] => text.parse::<i128>().ok()?,"),
    ("shared_decision_excludes_the_maximum", "rust", VALUES,
     "if low <= literal && literal <= high {", "if low <= literal && literal < high {"),
    ("extern_argument_reads_i32", "rust", EXTERN, "match value.parse::<i64>() {",
     "match value.parse::<i32>().map(i64::from) {"),
    ("containment_admits_one_below", "rust", TYPES,
     "|(low, high)| low <= value && value <= high", "|(low, high)| low - 1 <= value && value <= high"),
    ("c_literal_loses_the_i64_minimum", "rust", TYPES,
     "let body = if value == i128::from(i64::MIN) {", "let body = if value == i128::MIN {"),
    ("task_minimum_uses_the_limit_macro", "rust", TASK_C,
     '"(-INT32_C(2147483647) - INT32_C(1))".into()', '"INT32_MIN".into()'),
    ("lean_accumulation_excludes_the_limit", "lean", READER,
     "if acc * 10 + d ≤ limit then accumulate", "if acc * 10 + d < limit then accumulate"),
    ("lean_reader_ignores_the_type", "lean", READER,
     "(k.read text.toList).bind (narrow t ty)", "(k.read text.toList).bind (narrow t .i64)"),
    ("lean_extern_reader_is_wide", "lean", READER,
     "| .externArgument => ⟨9223372036854775807, 9223372036854775808⟩",
     "| .externArgument => ⟨18446744073709551615, 9223372036854775808⟩"),
    ("lean_rendering_loses_the_sign", "lean", RENDERING,
     "else if v < 0 ∨ ty.signed = true then .int64C (decide (v < 0)) (spellNat v.natAbs)\n"
     "    else .uint64C (spellNat v.natAbs)))",
     "else if v < 0 ∨ ty.signed = true then .int64C false (spellNat v.natAbs)\n"
     "    else .uint64C (spellNat v.natAbs)))"),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run([sys.executable, "scripts/gate_slot.py", "build", "--", "cargo", "test",
                          *config, "-p", "qcore-compiler", "--test", "r07_signed_literal_routes",
                          "--", "--test-threads", "2"], cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))
    return run.returncode, bool(re.search(r"^running \d+ tests", text, re.M)), ", ".join(failed)


def lean():
    run = subprocess.run(["lake", "build", "QCore.Vectors.LiteralReaderVectors",
                          "QCore.Vectors.LiteralRenderingVectors"], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    found = re.search(r"error: (QCore/\S+?:\d+):", run.stdout + run.stderr)
    return run.returncode, True, found[1] if found else ""


def main():
    chosen = sys.argv[1:]
    survived = 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, (name, text.count(old))
        try:
            file.write_bytes(text.replace(old, new).encode())
            code, valid, detail = (rust if side == "rust" else lean)()
        finally:
            file.write_bytes(original)
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        survived += verdict != "caught"
        print(f"{verdict:8} {name}: exit {code}; {detail}", flush=True)
    for side, run in (("rust", rust), ("lean", lean)):
        code, _, _ = run()
        print(f"baseline {side}: exit {code}", flush=True)
        survived += code != 0
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
