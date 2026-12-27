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

"""Mutation check for AXIS-DECLARATION-VECTORS and AXIS-DECLARATION-GRAMMAR.

Each mutation is one wrong rule. A Rust one must fail the named test of the
compiler package; a Lean one must make generated vector theorems false. A mutant
that does not compile is INVALID, not caught. Files are restored by rewriting
their bytes, and a green baseline runs last.

Usage (repository root, toolchain on PATH): python3 mutations.py [NAME...]
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
CHECK = "crates/qcore-frontend/src/check.rs"
PARSER = "crates/qcore-frontend/src/parser.rs"
FRONTEND = "crates/qcore-frontend/src/frontend.rs"
RULE = "proof/QCore/SourceValidation.lean"
CASES = "proof/QCore/AxisDeclarationCases.lean"
GRAMMAR = "proof/QCore/AxisDeclarationGrammar.lean"
LISTS = ("axis_declaration_vectors", "check_all_matches")
SPANS = ("axis_declaration_vectors", "source_diagnostics")
TOKENS = ("axis_declaration_grammar_vectors", "parser_reads")
SLICES = ("axis_declaration_grammar_vectors", "rebuilt_slices")

UNKNOWN = """                if let DimensionRef::Named(name) = &decl.dimension
                    && !environment.dimensions.contains(name)
                {
                    errors.push((CheckError::UnknownDimension(name.clone()), index));
                }
"""
DUPLICATE = """                if environment.axes.contains_key(&decl.name) {
                    errors.push((CheckError::DuplicateAxis(decl.name.clone()), index));
                } else {
                    environment.axes.insert(decl.name.clone(), decl.clone());
                }
"""

# name, test (or "lean-cases" / "lean-grammar"), file, old, new
MUTATIONS = [
    ("first_loop_reports_the_index_before", LISTS, CHECK,
     "DuplicateDimension(decl.name.clone()), index)",
     "DuplicateDimension(decl.name.clone()), index.saturating_sub(1))"),
    ("first_loop_stops_at_one_error", LISTS, CHECK,
     "errors.push((CheckError::DuplicateDimension(decl.name.clone()), index));",
     "errors.push((CheckError::DuplicateDimension(decl.name.clone()), index));\n"
     "                break;"),
    ("second_loop_reports_the_duplicate_first", LISTS, CHECK,
     UNKNOWN + DUPLICATE, DUPLICATE + UNKNOWN),
    ("second_loop_forgets_an_invalid_axis", LISTS, CHECK, UNKNOWN,
     UNKNOWN.replace("index));\n", "index));\n                    continue;\n")),
    ("second_loop_refuses_forward_references", LISTS, CHECK,
     "&& !environment.dimensions.contains(name)",
     "&& !program.declarations[..index].iter().any(|earlier| matches!(earlier, "
     "Declaration::Dimension(earlier) if earlier.name == *name))"),
    ("second_loop_reads_the_count_nominal", LISTS, CHECK,
     "if let DimensionRef::Named(name) = &decl.dimension",
     "if let DimensionRef::Named(name) | DimensionRef::Count(name) = &decl.dimension"),
    ("second_loop_mixes_the_two_namespaces", LISTS, CHECK,
     "if environment.axes.contains_key(&decl.name) {",
     "if environment.axes.contains_key(&decl.name)\n"
     "                    || environment.dimensions.contains(&decl.name)\n                {"),
    ("frontend_attributes_to_the_next_slice", SPANS, FRONTEND,
     ".get(index)\n                                .map_or(Span { start: 0, end: 0 }, |slice| slice.origin)",
     ".get(index + 1)\n                                .map_or(Span { start: 0, end: 0 }, |slice| slice.origin)"),
    ("parser_accepts_any_word_for_ordered", TOKENS, PARSER,
     'self.expect_word("Ordered")?;', "self.identifier()?;"),
    ("parser_swaps_total_and_peak", TOKENS, PARSER,
     "Ok(AxisMode::CostTotal)", "Ok(AxisMode::CostPeak)"),
    ("parser_reads_count_as_a_name", TOKENS, PARSER,
     'if self.at_word("Count") {', 'if self.at_word("Count") && self.cursor % 2 == 0 {'),
    ("parser_reserves_its_own_words", TOKENS, PARSER,
     "TokenKind::Word(word) => {", 'TokenKind::Word(word) if word != "quant" => {'),
    ("frontend_forgets_the_separator", SLICES, FRONTEND,
     """            let start = axis_source.len();
            axis_source.push_str(""",
     """            let start = axis_source.len().saturating_sub(1);
            axis_source.push_str("""),
    ("frontend_maps_to_the_last_slice", SLICES, FRONTEND,
     ".find(|slice| slice.start <= span.start && span.start < slice.end)",
     ".find(|slice| slice.start < span.start && span.start < slice.start)"),
    ("lean_first_loop_forgets_names", "lean-cases", RULE,
     "dimensionErrors rest (index + 1) (name :: seen)\n  | .axis _",
     "dimensionErrors rest (index + 1) seen\n  | .axis _"),
    ("lean_second_loop_keeps_the_index", "lean-cases", RULE,
     "axisErrors dimensions rest (index + 1) (axis.name :: seen)\n\ndef",
     "axisErrors dimensions rest index (axis.name :: seen)\n\ndef"),
    ("lean_axis_errors_come_first", "lean-cases", RULE,
     "dimensionErrors decls 0 [] ++ axisErrors (dimensionNames decls) decls 0 []",
     "axisErrors (dimensionNames decls) decls 0 [] ++ dimensionErrors decls 0 []"),
    ("lean_mode_without_the_dot", "lean-grammar", GRAMMAR,
     "(expect .dot tokens.tail).andThen fun _ tokens =>\n      if atWord \"total\"",
     "(identifier tokens.tail).andThen fun _ tokens =>\n      if atWord \"total\""),
    ("lean_count_is_a_plain_name", "lean-grammar", GRAMMAR,
     'if atWord "Count" tokens then', 'if atWord "count" tokens then'),
]


def rust(test):
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"], cwd=ROOT,
                            capture_output=True, text=True, check=True).stdout.splitlines()
    run = subprocess.run(["cargo", "test", *config, "-p", "qcore-compiler", "--test", *test],
                         cwd=ROOT, capture_output=True, text=True)
    text = run.stdout + run.stderr
    found = re.search(r"(\d+ of \d+ \w+ differ from Lean)", text) or re.search(
        r"panicked at ([^\n]*\n[^\n]*)", text)
    return run.returncode, "running 1 test" in text, found[1].replace("\n", " ") if found else ""


def definitions(path, *spans):
    """The text of a module between marks, without its imports."""
    text = (ROOT / path).read_text()
    parts = []
    for start, stop in spans:
        begin = text.index(start)
        parts.append(text[begin:text.index(stop, begin)])
    return "".join(parts)


def lean(side):
    """Definitions and vectors only: the proofs between them would fail first."""
    text = definitions(RULE, ("namespace", "theorem dimensionErrors_head"))
    text += "end QCore.SourceValidation\n"
    if side == "lean-cases":
        module = "AxisDeclarationCases"
        text += definitions(CASES, ("namespace", "/-! ### The family"))
    else:
        module = "AxisDeclarationGrammar"
        text += definitions(GRAMMAR, ("namespace", "/-! ### The printer"),
                            ("/-! ### The shared vectors", "/-- A row reads as"))
    vectors = (ROOT / f"proof/QCore/Vectors/{module}Vectors.lean").read_text()
    text += f"end QCore.{module}\n" + vectors[vectors.index("namespace"):]
    scratch = ROOT / "private/mutation-vectors.lean"
    scratch.parent.mkdir(exist_ok=True)
    scratch.write_text(text)
    run = subprocess.run(["lake", "env", "lean", str(scratch)], cwd=ROOT / "proof",
                         capture_output=True, text=True)
    output = run.stdout + run.stderr
    failed = len(re.findall(r"error: Tactic `decide` proved that the proposition", output))
    others = len(re.findall(r": error", output)) - failed
    return run.returncode, others == 0, f"{failed} vector theorems false" if failed else ""


def main():
    chosen = sys.argv[1:]
    survived = 0
    for name, side, path, old, new in MUTATIONS:
        if chosen and name not in chosen:
            continue
        file = ROOT / path
        original = file.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, f"{name}: {text.count(old)} places"
        try:
            file.write_bytes(text.replace(old, new).encode())
            code, valid, detail = lean(side) if isinstance(side, str) else rust(side)
        finally:
            file.write_bytes(original)
        assert file.read_bytes() == original
        verdict = "INVALID" if not valid else "caught" if code else "SURVIVED"
        survived += verdict != "caught"
        print(f"{verdict:8} {name}: exit {code}; {detail}", flush=True)
    for side in (LISTS, SPANS, TOKENS, SLICES, "lean-cases", "lean-grammar"):
        code, valid, _ = lean(side) if isinstance(side, str) else rust(side)
        label = side if isinstance(side, str) else " ".join(side)
        print(f"baseline {label}: exit {code}", flush=True)
        survived += code != 0 or not valid
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
