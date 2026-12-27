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

"""Mutation check for INTEGER-LITERAL-EXTREMA.

Each mutation undoes one part of one fix. A Rust one must fail
`integer_literal_extrema` or `r07_signed_literal_routes`; a Lean one must fail the
build of the two vector modules. Files are restored by rewriting their bytes and a
green baseline runs last. A mutant that does not compile as Rust is INVALID, not
caught.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CALL = "crates/qcore-core/src/extern_call.rs"
EXTERN_C = "crates/qcore-core/src/extern_c_emit.rs"
EXTERN = "crates/qcore-frontend/src/source_extern.rs"
TYPES = "crates/qcore-core/src/scalar_types.rs"
SRC = "crates/qcore-core/src/"
READER = "proof/QCore/LiteralReader.lean"
RENDERING = "proof/QCore/LiteralRendering.lean"
SHARED = '''    if value == i32::MIN {
        "INT32_MIN".to_owned()'''

# name, side, file, old, new
MUTATIONS = [
    # EXTERN-ARGUMENT-U64-RANGE
    ("argument_reader_stops_at_i64", "rust", EXTERN,
     "let Some((value, _)) = wide_signed_integer(integer, 0) else {",
     "let Some((value, _)) = wide_signed_integer(integer, 0)\n"
     "                        .filter(|(value, _)| i64::try_from(*value).is_ok())\n"
     "                    else {"),
    ("argument_range_admits_one_above", "rust", CALL,
     "if low <= literal && literal <= high {\n            Ok(())",
     "if low <= literal && literal <= high + 1 {\n            Ok(())"),
    ("argument_wraps_to_i64", "rust", EXTERN, "ExternArgument::Data(value)\n",
     "ExternArgument::Data(i128::from(value as i64))\n"),
    ("error_arm_literal_unchecked", "rust", CALL,
     "typing.integer_argument(*literal, *abi, program.target.as_ref())",
     "typing.integer_argument(*literal & 0, *abi, program.target.as_ref())"),
    ("no_target_window_dropped", "rust", CALL,
     "Some(ty) if ty.is_target_width() && target.is_none() && narrow => return Ok(()),",
     "Some(ty) if ty.is_target_width() && target.is_none() => return Ok(()),"),
    # EXTERN-ARGUMENT-I64-MIN-RENDERING
    ("argument_minimum_is_bare", "rust", EXTERN_C, "if value == i128::from(i64::MIN) {",
     "if value == i128::MIN {"),
    ("argument_past_i64_is_bare", "rust", EXTERN_C, "} else if value > i128::from(i64::MAX) {",
     "} else if value > i128::from(u64::MAX) {"),
    # INT32-C-MINIMUM-RENDERING
    ("shared_constant_loses_the_minimum", "rust", TYPES, SHARED,
     SHARED.replace("i32::MIN {", "i32::MIN && value > 0 {")),
    ("std_io_writes_the_direct_form", "rust", SRC + "std_io_c_emit.rs",
     "StdIoOperand::Literal(value) => Ok(c_i32_constant(*value)),",
     "StdIoOperand::Literal(value) => Ok(format!(\"INT32_C({value})\")),"),
    ("std_buffer_field_writes_the_direct_form", "rust", SRC + "std_buffer_c_emit.rs",
     ".map(st::c_i32_constant)", ".map(|value| format!(\"INT32_C({value})\"))"),
    ("std_buffer_conversion_writes_the_direct_form", "rust", SRC + "std_buffer_c_emit.rs",
     "(st::c_i32_constant(*value), ScalarType::I32)",
     "(format!(\"INT32_C({value})\"), ScalarType::I32)"),
    ("resource_calls_writes_the_direct_form", "rust", SRC + "resource_calls_c_emit.rs",
     "BufferOperand::Literal(value) => c_i32_constant(*value),",
     "BufferOperand::Literal(value) => format!(\"INT32_C({value})\"),"),
    ("std_string_binding_writes_the_direct_form", "rust", SRC + "std_string_c_emit.rs",
     "                    c_i32_constant(*value)\n",
     "                    format!(\"INT32_C({value})\")\n"),
    ("std_socket_binding_writes_the_direct_form", "rust", SRC + "std_socket_c_emit.rs",
     "c_i32_constant(*value)", "format!(\"INT32_C({value})\")"),
    ("extern_binding_writes_the_direct_form", "rust", EXTERN_C,
     "st::c_i32_constant(literal.literal)", "format!(\"INT32_C({})\", literal.literal)"),
    ("task_mutex_writes_the_direct_form", "rust", SRC + "task_mutex_c_emit.rs",
     "c_i32_constant(program.initial[buffer])",
     "format!(\"INT32_C({})\", program.initial[buffer])"),
    # Lean
    ("lean_shared_constant_loses_the_minimum", "lean", RENDERING,
     "if v = -2147483648 then .int32Min else plainI32 v", "plainI32 v"),
    ("lean_argument_minimum_is_bare", "lean", RENDERING,
     "  if v = -9223372036854775808 then .int64Min\n  else if 9223372036854775807 < v",
     "  if 9223372036854775807 < v"),
    ("lean_argument_past_i64_is_bare", "lean", RENDERING,
     "  else if 9223372036854775807 < v then .uint64C (spellNat v.natAbs)\n", ""),
    ("lean_argument_reader_ignores_the_type", "lean", READER,
     "    else narrow t ty v\n", "    else some v\n"),
    ("lean_argument_reader_guesses_without_a_target", "lean", READER,
     "then some v else none\n", "then some v else some v\n"),
]


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run([sys.executable, "scripts/gate_slot.py", "build", "--", "cargo", "test",
                          *config, "-p", "qcore-compiler", "--no-fail-fast", "--test",
                          "integer_literal_extrema", "--test", "r07_signed_literal_routes",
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
