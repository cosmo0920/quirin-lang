// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card `SOURCE-WRONG-ACCEPTANCES`: a function has one body, and no token around
//! it is dropped.
//!
//! `SourceParser::function_body` used to take the last brace group before a
//! declaration or the end of the file. `fn main() -> i32 effects { } { return 3; }
//! { return 0; }` compiled and returned 0. The first test compares the parser with
//! `QCore.FunctionTail` on shared item lists; the others are whole programs.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::VectorFile;
use qcore_compiler::{CompileOptions, SourceFile, compile_files, parse_source_program};

/// Result types, as one Lean `type` item each: the shapes tracked sources write.
const TYPES: [&str; 14] = [
    "i32",
    "own<own<Buffer>>",
    "result<i32, Failure>",
    "own<>",
    "(i32, i32)",
    "[i32]",
    "&[i32]",
    "*i32",
    "!",
    "fn() -> i32",
    "fn(i32) -> own<Buffer>",
    "quant<n where n := 2>",
    "quant[| credit, { a = 1 } where 2 > 1 |]",
    "own<quant<3>>",
];

/// Tokens that belong to no clause, type or declaration.
const OTHERS: [&str; 8] = ["7", "axis", "\"s\"", ",", "=", "->", "(x)", "::"];
/// Those of them that cannot begin a type.
const NOT_A_TYPE: [&str; 5] = ["7", "\"s\"", ",", "=", "->"];

const BEFORE: &str = "fn before() -> i32 { return 1; }\n";

/// The program, and the byte offset of each item.
fn spell(items: &[&str], ty: &str, other: &str) -> (String, Vec<usize>) {
    let mut text = format!("{BEFORE}fn f(x: i32) ->");
    let mut starts = Vec::new();
    for (index, item) in items.iter().enumerate() {
        text.push(' ');
        starts.push(text.len());
        text.push_str(match *item {
            "type" if index == 0 => ty,
            "type" => "i32",
            "block" => "{ }",
            "semicolon" => ";",
            "start" => "const C: i32 = 0;",
            "other" => other,
            clause => clause,
        });
    }
    (text, starts)
}

#[test]
fn the_parser_reads_every_tail_as_lean_does() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-frontend/tests/vectors/function_tail.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.FunctionTail");
    let (mut rows, mut read, mut runs, mut mismatches) = (0, 0, 0, Vec::new());
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let items = row.str_list("items");
        let expected = row.expected_ctor();
        let index = usize::try_from(expected.arg_int(0, &row.id)).unwrap();
        rows += 1;
        read += usize::from(expected.ctor == "body");
        let types = if items.first() == Some(&"type") {
            &TYPES[..]
        } else {
            &TYPES[..1]
        };
        let others = match items.iter().position(|item| *item == "other") {
            None => &OTHERS[..1],
            Some(0) => &NOT_A_TYPE[..],
            Some(_) => &OTHERS[..],
        };
        for (ty, other) in types
            .iter()
            .flat_map(|ty| others.iter().map(move |other| (ty, other)))
        {
            let (text, starts) = spell(&items, ty, other);
            runs += 1;
            let got = match parse_source_program(&text) {
                Ok(program) => {
                    let function = &program.declarations[1].value;
                    let body = function.body.as_ref().expect("a body").span.start;
                    ("body", Some(body))
                }
                Err(error) => ("refused", Some(error.span.start)),
            };
            // A tail that ends too early is reported at the function.
            let at = starts.get(index).copied().unwrap_or(BEFORE.len());
            if got != (expected.ctor, Some(at)) {
                mismatches.push(format!(
                    "{}: {text}\nLean {expected:?}\nRust {got:?}",
                    row.id
                ));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {runs} differ; first:\n{}",
        mismatches.len(),
        mismatches[0]
    );
    assert_eq!((rows, read), (934, 10));
}

fn driver(source: &str) -> Result<String, (String, usize)> {
    compile_files(
        &[SourceFile::new("tail.qr", source)],
        &CompileOptions::default(),
    )
    .map(|module| module.c_source.expect("emitted C"))
    .map_err(|errors| (errors[0].code.to_string(), errors[0].location.column - 1))
}

/// `MARK` is where the refusal must point.
const MARK: &str = "§";

/// Programs that compiled, or parsed, with something dropped, and three that
/// must stay refused.
const DROPPED: [&str; 16] = [
    "fn main() -> i32 effects { } { return 3; } §{ return 0; }",
    "fn main() -> i32 effects { } { return undefined_name; } §7 7 { return 0; }",
    "fn main() -> unit effects { } { return; } §{ return; }",
    "fn main() -> i32 effects { } §7 { return 0; }",
    "fn main() -> i32 effects { } §effects { io } { return 0; }",
    "fn main() -> i32 effects §7 { } { return 0; }",
    // With no effects clause the driver refused at Q020; the parser accepted.
    "fn main() -> i32 { return 3; } §{ return 0; }",
    "fn main() -> i32 { return 3; } §7 { return 0; }",
    "fn main() -> i32 §7 { return 0; }",
    // The function after it was swallowed.
    "fn a() -> i32 { return 1; } §axis fn main() -> i32 { return 0; }",
    "fn a() -> i32 effects { } { return 1; } §axis fn main() -> i32 { return 0; }",
    // The effects row was taken for the body.
    "fn a() -> i32 effects { } §fn main() -> i32 { return 0; }",
    "fn main() -> i32 { return 0; } §pub fn b() -> i32 { return 1; }",
    // Refused before too, for want of a body: these items belong to contract
    // modules, and the body's end is what keeps them out here.
    "fn main() -> i32 { return 1; } §alias #N = @c_name;",
    "fn main() -> i32 { return 1; } §alias extern fn g = h;",
    "fn main() -> i32 { return 1; } §[[quant #platform Linux]] extern fn h() -> unit;",
];

#[test]
fn what_was_dropped_is_refused_where_it_stands() {
    for marked in DROPPED {
        let at = marked.find(MARK).unwrap();
        let source = marked.replace(MARK, "");
        let error = parse_source_program(&source).expect_err(&source);
        assert_eq!(error.span.start, at, "{source}: {}", error.message);
        assert_eq!(driver(&source), Err(("Q000".to_owned(), at)), "{source}");
    }
}

#[test]
fn one_body_compiles_and_is_the_one_written() {
    for source in [
        "fn main() -> i32 { return 3; }",
        "fn main() -> i32 effects { } { return 3; }",
        "fn main() -> i32 effects { } { return 3; } fn b() -> i32 { return 0; }",
        "fn b() -> i32 { return 0; } fn main() -> i32 { return 3; }",
    ] {
        let emitted = driver(source).expect(source);
        assert!(emitted.contains("INT32_C(3)"), "{source}\n{emitted}");
    }
}
