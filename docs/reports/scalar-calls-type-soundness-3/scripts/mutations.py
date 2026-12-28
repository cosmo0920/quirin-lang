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

"""Mutation check for the third slice of SCALAR-CALLS-TYPE-SOUNDNESS.

Each mutation is one wrong rule about printing. A `rust` one must fail
`scalar_calls_typing_vectors.rs`. A `lean` one must make vector theorems of
`ScalarCallsPrintingVectors` false. A `proof` one must break a proof. A mutant that
does not compile is INVALID, not caught. Files are restored by rewriting their bytes,
and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME|SIDE...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CORE = "crates/qcore-core/src/scalar_calls.rs"
TYPES = "crates/qcore-core/src/scalar_types.rs"
READER = "crates/qcore-frontend/src/source_scalar_calls.rs"
DRIVER = "crates/qcore-verification/src/driver.rs"
OUTPUT = "proof/QCore/ScalarCallsOutput.lean"
TYPING = "proof/QCore/ScalarCallsTyping.lean"

# name, side, file, old, new (the first occurrence)
MUTATIONS = [
    # The `io` row
    ("checker_ignores_the_io_row", "rust", CORE,
     "if program.functions[id].declared_io == Some(false) && io_functions",
     "if false && io_functions"),
    ("checker_loses_a_callees_io", "rust", CORE,
     "            io_functions.extend(component.iter().copied());", "            {}"),
    ("checker_prints_without_io", "rust", CORE,
     "                self.io = true;\n                self.builtin_print = true;",
     "                self.builtin_print = true;"),
    ("checker_writes_a_line_without_io", "rust", CORE,
     "                self.io = true;\n                TStatement::Line(*line, e)",
     "                TStatement::Line(*line, e)"),
    ("checker_flushes_without_io", "rust", CORE,
     "                self.io = true;\n                TStatement::Flush",
     "                TStatement::Flush"),
    # `print(EXPR);` is the form of modules that use `i32` alone
    ("checker_prints_beside_newer_forms", "rust", CORE,
     "    if widened && let Some(id) = builtin_print {",
     "    if false && let Some(id) = builtin_print {"),
    ("checker_prints_beside_a_line", "rust", CORE,
     "                *self.widened = true;\n                let e = self.elab().default(e, 0)?;",
     "                let e = self.elab().default(e, 0)?;"),
    ("checker_prints_beside_a_flush", "rust", CORE,
     "                *self.widened = true;\n                self.io = true;\n"
     "                TStatement::Flush",
     "                self.io = true;\n                TStatement::Flush"),
    ("checker_renders_a_bool_in_hex", "rust", CORE,
     "ScalarType::Bool) if line.rendering() == Rendering::Hex =>",
     "ScalarType::Bool) if false && line.rendering() == Rendering::Hex =>"),
    # The lines of a run
    ("evaluator_writes_lines_backwards", "rust", CORE,
     "                out.lines\n                    .push(crate::std_io::rendered_text_line("
     "line.level(), &body));",
     "                out.lines\n                    .insert(0, crate::std_io::rendered_text_line("
     "line.level(), &body));"),
    ("evaluator_prints_numbers_backwards", "rust", CORE,
     "                out.stdout.push(v);", "                out.stdout.insert(0, v);"),
    ("evaluator_forgets_the_level", "rust", CORE,
     "rendered_text_line(line.level(), &body)", "rendered_text_line(None, &body)"),
    ("evaluator_loses_the_lines_of_a_raise", "rust", CORE,
     "                lines: out.lines,\n                result,",
     "                lines: if error.is_some() { vec![] } else { out.lines },\n"
     "                result,"),
    ("rendering_drops_leading_zeros", "rust", TYPES,
     "        width = (bits / 4) as usize\n", "        width = (bits / 8) as usize\n"),
    ("rendering_shows_the_magnitude", "rust", TYPES,
     "        value + (1i128 << bits)\n", "        value.abs()\n"),
    ("rendering_shows_a_bool_as_a_number", "rust", TYPES,
     'if value == 1 { "true" } else { "false" }', 'if value == 1 { "1" } else { "0" }'),
    ("reader_reads_a_log_as_a_print", "rust", READER,
     "(Line::Log(level, rendering), operand)",
     "({ let _ = level; Line::Print(rendering) }, operand)"),
    ("compiler_publishes_no_single_line", "rust", DRIVER,
     "let lines = (!observed.lines.is_empty()).then(|| {",
     "let lines = (observed.lines.len() > 1).then(|| {"),
    # Lean
    ("lean_io_is_not_checked", "lean", TYPING, "ioOk tp = true ∧ printOk", "printOk"),
    ("lean_print_beside_newer_forms", "lean", TYPING, " ∧ printOk tp = true then", " then"),
    ("lean_flush_needs_no_io", "lean", TYPING,
     "  | .line _ _ => true\n  | .flush => true\n", "  | .line _ _ => true\n  | .flush => false\n"),
    ("lean_lines_are_backwards", "lean", TYPING,
     "output := fuel.output ++ [line]", "output := line :: fuel.output"),
    ("lean_hex_is_one_short", "lean", OUTPUT, "  | .i64 | .u64 => some 16", "  | .i64 | .u64 => some 15"),
    ("lean_dec_has_nineteen_digits", "lean", OUTPUT, "(decimal 19 n.natAbs)", "(decimal 18 n.natAbs)"),
    ("lean_hex_of_the_magnitude", "lean", OUTPUT,
     "(if n < 0 then n + 16 ^ k else n).toNat", "n.natAbs"),
    # Proofs
    ("soundness_without_the_io_row", "proof", TYPING, "ioOk tp = true ∧ printOk", "printOk"),
    ("soundness_with_a_flush_without_io", "proof", TYPING,
     "  | .line _ _ => true\n  | .flush => true\n", "  | .line _ _ => true\n  | .flush => false\n"),
    ("soundness_with_a_bool_in_hex", "proof", TYPING,
     "        if l.rendering = .hex ∧ s = .bool then none", "        if False then none"),
    ("soundness_with_a_print_of_any_type", "proof", TYPING,
     "        (elabExpr S locals e (.scalar .i32)).map fun x => (.print x.1, locals)",
     "        (elabExpr S locals e (.scalar .u8)).map fun x => (.print x.1, locals)"),
    ("rendering_with_nineteen_digits", "proof", OUTPUT,
     "(decimal 19 n.natAbs)", "(decimal 18 n.natAbs)"),
    ("rendering_hex_of_the_magnitude", "proof", OUTPUT,
     "(if n < 0 then n + 16 ^ k else n).toNat", "n.natAbs"),
]

RUST_TESTS = "running 14 tests"


def rust():
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run([sys.executable, "scripts/gate_slot.py", "build", "--", "cargo", "test",
                          *config, "-p", "qcore-compiler", "--test", "scalar_calls_typing_vectors",
                          "--", "--test-threads", "2"], cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    found = sorted(set(re.findall(r"(\d+ of \d+ rows differ)[^\n]*\n(\w+)", text)))
    other = re.search(r"panicked at ([^\n]*\n[^\n]*)", text)
    detail = "; ".join(f"{a}, first {b}" for a, b in found) or (other[1] if other else "")
    return run.returncode, RUST_TESTS in text, detail.replace("\n", " ")[:300]


def lake(source):
    scratch = ROOT / "private/mutation-printing.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(source)
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    return run.returncode, run.stdout + run.stderr


def between(text, start, end):
    begin = text.index(start)
    return text[begin:text.index(end, begin)]


def lean():
    """Definitions and vectors only: the proofs between them would fail first."""
    output, typing, constructs, printing, vectors = (
        (ROOT / "proof/QCore" / name).read_text() for name in (
            "ScalarCallsOutput.lean", "ScalarCallsTyping.lean", "ScalarCallsConstructs.lean",
            "ScalarCallsPrinting.lean", "Vectors/ScalarCallsPrintingVectors.lean"))
    imports = {line for text in (output, typing) for line in re.findall(r"^import .*$", text, re.M)}
    source = ["\n".join(sorted(imports - {"import QCore.ScalarCallsOutput"})) + "\n",
              between(output, "namespace", "theorem number_append"),
              between(output, "/-! ## Rendering -/", "theorem hexDigits_total"),
              "end QCore.ScalarCallsOutput\n",
              # `render_total` is opened for the proofs, which are left out here.
              between(typing, "namespace", "/-! ## Soundness of the operations")
              .replace(" render_total)", ")"),
              between(typing, "/-- The checker's decision, then the outcome",
                      "/-- **No program is decided"),
              "end QCore.ScalarCallsTyping\n",
              between(constructs, "namespace", "theorem decideModule_never_stuck"),
              "end QCore.ScalarCallsConstructs\n",
              between(printing, "namespace", "theorem observe_never_stuck"),
              "end QCore.ScalarCallsPrinting\n",
              vectors[vectors.index("namespace"):]]
    code, text = lake("".join(source))
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition", text))
    # A wrongly accepted program can also run past `decide`'s recursion limit. That is
    # counted apart, and alone it catches nothing.
    deep = len(re.findall(r"error: maximum recursion depth has been reached", text))
    others = len(re.findall(r"error", text)) - failed - deep
    detail = f"{failed} vector theorems false" + (f", {deep} undecided" if deep else "")
    return code, others == 0 and (code == 0 or failed > 0), detail if failed else text[:300]


def proof():
    """The two modules, each against the built version of what it imports: the errors
    must lie in the proofs."""
    failures, valid, codes = [], True, 0
    for path, heading in ((OUTPUT, "theorem number_append"),
                          (TYPING, "/-! ## Soundness of the operations")):
        source = (ROOT / path).read_text()
        code, text = lake(source)
        starts = [(source[:m.start()].count("\n") + 1, m[1])
                  for m in re.finditer(r"^\s*(?:theorem|def|inductive|structure) (\S+)", source,
                                       re.M)]
        first = source[:source.index(heading)].count("\n") + 1
        lines = [int(n) for n in re.findall(r"\.lean:(\d+):\d+: error", text)]
        failures += sorted({[n for at, n in starts if at <= line][-1] for line in lines})
        valid, codes = valid and all(line >= first for line in lines), codes or code
    return codes, valid, "fails in " + ", ".join(failures) if failures else ""


SIDES = {"lean": lean, "proof": proof, "rust": rust}


def main():
    chosen = sys.argv[1:]
    missed = 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen and side not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        assert old in text, name
        try:
            file.write_bytes(text.replace(old, new, 1).encode())
            code, valid, detail = SIDES[side]()
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        missed += verdict != "caught"
        print(f"{verdict:8} {name}: exit {code}; {detail}", flush=True)
    for side, run in SIDES.items():
        if chosen and side not in chosen and side not in {m[1] for m in MUTATIONS if m[0] in chosen}:
            continue
        code, _, detail = run()
        print(f"baseline {side}: exit {code} {detail if code else ''}".rstrip(), flush=True)
        missed += code != 0
    return 1 if missed else 0


if __name__ == "__main__":
    sys.exit(main())
