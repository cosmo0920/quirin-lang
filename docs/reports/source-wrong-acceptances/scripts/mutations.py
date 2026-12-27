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
"""Mutation check for SOURCE-WRONG-ACCEPTANCES.

Each mutation undoes one part of one fix. A Rust one must fail `function_tail` or
`r07_signed_literal_routes`; a Lean one must fail the build of the modules and
their vectors. The loop, the byte-exact restore and the final green baseline are
those of `integer-literal-extrema/scripts/mutations.py`.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import importlib.util
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve()
SPEC = importlib.util.spec_from_file_location(
    "extrema_mutations", HERE.parents[2] / "integer-literal-extrema/scripts/mutations.py")
harness = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(harness)

FRONT = "crates/qcore-frontend/src/frontend.rs"
CALL = "crates/qcore-core/src/extern_call.rs"
TAIL = "proof/QCore/FunctionTail.lean"
POSITIONS = "proof/QCore/ScalarPositions.lean"
READER = "proof/QCore/LiteralReader.lean"
AFTER = '''                return Err(self.error(
                    next,
                    "expected a QCore declaration after the function's body",
                ));
'''
STRAY = '''                _ => {
                    return Err(self.error(
                        cursor,
                        "expected `effects { … }`, `contract { … }` or the function's body",
                    ));
                }
'''

harness.MUTATIONS = [
    # FUNCTION-TAIL-BLOCK-IS-DISCARDED
    ("first_body_wins_and_the_rest_is_ignored", "rust", FRONT,
     "                if next == self.tokens.len() || self.is_declaration_start(next) {\n"
     "                    return Ok(cursor);\n",
     "                if next <= self.tokens.len() {\n                    return Ok(cursor);\n"),
    ("last_block_is_the_body", "rust", FRONT, AFTER,
     "                cursor = next;\n                continue;\n"),
    ("stray_token_before_the_body_is_skipped", "rust", FRONT, STRAY,
     "                _ => {\n                    cursor += 1;\n                    continue;\n"
     "                }\n"),
    ("second_effects_clause_is_read", "rust", FRONT, "if !clauses.insert(clause) {",
     'if !clauses.insert(clause) && clause == "contract" {'),
    ("result_type_takes_one_more_token", "rust", FRONT, "Some(_) => cursor += 1,",
     "Some(_) => cursor += 1 + usize::from(!self.symbol(cursor + 1, Symbol::LeftBrace)),"),
    # EXTERN-ERROR-ARM-VALUE-TYPE
    ("arm_ignores_the_type", "rust", CALL,
     "typing.bound_argument(event, parameter, *value, *abi)",
     "typing.bound_argument(event, parameter, *value, *abi).or(Ok(()))"),
    ("call_ignores_the_type", "rust", CALL,
     "typing.bound_argument(index, parameter, *value, *abi)",
     "typing.bound_argument(index, parameter, *value, *abi).or(Ok(()))"),
    ("integer_types_convert", "rust", CALL,
     "(Some(declared), Some(supplied)) if declared != supplied => {",
     "(Some(declared), Some(supplied))\n"
     "                if declared != supplied\n"
     "                    && !(declared.is_integer() && supplied.is_integer()) =>\n"
     "            {"),
    # EXTERN-ARGUMENT-NO-TARGET-RANGE
    ("no_target_means_64_bits", "rust", CALL, "[true, true] => Ok(()),", "[_, true] => Ok(()),"),
    ("no_target_admits_what_no_width_holds", "rust", CALL,
     "[false, false] => Err(Some(ValueRefusal::LiteralOutOfRange { literal, ty })),",
     "[false, false] => Ok(()),"),
    ("no_target_blames_the_literal", "rust", CALL,
     "_ => Err(Some(ValueRefusal::NoRecordedTarget { ty })),",
     "_ => Err(Some(ValueRefusal::LiteralOutOfRange { literal, ty })),"),
    # Lean
    ("lean_body_may_be_followed_by_anything", "lean", TAIL, "  | item :: _ => item == .start",
     "  | _ :: _ => true"),
    ("lean_effects_may_repeat", "lean", TAIL, "      | .block :: rest => clauses true c (i + 2) rest",
     "      | .block :: rest => clauses e c (i + 2) rest"),
    ("lean_bound_argument_converts", "lean", POSITIONS, "  decide (supplied = declared)\n",
     "  decide (supplied = declared ∨ declared = .i64)\n"),
    ("lean_no_target_means_64_bits", "lean", READER,
     "if fits (some .w32) ty v && fits (some .w64) ty v then", "if fits (some .w64) ty v then"),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=harness.ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run([sys.executable, "scripts/gate_slot.py", "build", "--", "cargo", "test",
                          *config, "-p", "qcore-compiler", "--no-fail-fast", "--test",
                          "function_tail", "--test", "r07_signed_literal_routes",
                          "--", "--test-threads", "4"], cwd=harness.ROOT, capture_output=True,
                         text=True)
    text = run.stdout + run.stderr
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))
    return run.returncode, bool(re.search(r"^running \d+ tests", text, re.M)), ", ".join(failed)


def lean():
    run = subprocess.run(["lake", "build", "QCore.Vectors.FunctionTailVectors",
                          "QCore.Vectors.ScalarPositionsVectors",
                          "QCore.Vectors.LiteralReaderVectors"], cwd=harness.ROOT / "proof",
                         capture_output=True, text=True)
    found = re.search(r"error: (QCore/\S+?:\d+):", run.stdout + run.stderr)
    return run.returncode, True, found[1] if found else ""


harness.rust, harness.lean = rust, lean
sys.exit(harness.main())
