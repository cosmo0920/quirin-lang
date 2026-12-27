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

//! Follow-up `FUNCTION-NAME-TAIL-IS-DISCARDED` (row R07): no token between a
//! declaration's name and the token that opens the rest of it is dropped.
//!
//! `SourceParser` used to search for the opening token, so
//! `fn main 7 7 () -> i32 …` compiled. The first test compares the parser with
//! `QCore.DeclarationHead` on shared item lists; the others are whole programs.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::VectorFile;
use qcore_compiler::{CompileOptions, SourceFile, compile_files, parse_source_program};

/// The words of a declaration, and how it goes on from its opening item.
type Spelling = (
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
);

fn spelling(kind: &str) -> Spelling {
    match kind {
        "function" => (
            &["fn", "extern fn", "unsafe extern fn"],
            &[("paren", "(x: i32) -> i32")],
        ),
        "type" => (&["type"], &[("equals", "= i32;"), ("brace", "{ a: i32 }")]),
        "constant" => (&["const"], &[("colon", ": i32 = 0;")]),
        "error" => (&["error"], &[("brace", "{ A; }")]),
        "resource" => (
            &["resource type"],
            &[("brace", "{ repr = i32; footprint = x; destructor = d; }")],
        ),
        "scope" => (
            &["verify scope"],
            &[(
                "brace",
                "{ plugin qcore.libevent profile default capabilities { resource_contracts }; }",
            )],
        ),
        other => panic!("kind {other}"),
    }
}

/// Tokens that are no name and open no declaration, as one Lean `other` each.
const OTHERS: [&str; 8] = ["7", "\"s\"", ",", "<", "->", "::", ";", "[x]"];

const BEFORE: &str = "fn before() -> i32 { return 1; }\n";

#[test]
fn the_parser_reads_every_head_as_lean_does() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-frontend/tests/vectors/declaration_head.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.DeclarationHead");
    let (mut rows, mut opened, mut mismatches) = (0, 0, Vec::new());
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let kind = row.str("kind");
        let items = row.str_list("items");
        let expected = row.expected_ctor();
        let index = usize::try_from(expected.arg_int(0, &row.id)).unwrap();
        rows += 1;
        opened += usize::from(expected.ctor == "opened");
        let (words, bodies) = spelling(kind);
        for (word, other) in words
            .iter()
            .flat_map(|word| OTHERS.iter().map(move |other| (word, other)))
        {
            let mut text = format!("{BEFORE}{word}");
            let mut starts = Vec::new();
            for (at, item) in items.iter().enumerate() {
                text.push(' ');
                starts.push(text.len());
                let body = bodies.iter().find(|(opener, _)| opener == item);
                text.push_str(match (*item, body) {
                    // The item that opens the declaration brings the rest of it.
                    (_, Some((_, body))) if at > 0 => body,
                    ("name", _) => "n",
                    ("paren", _) => "( )",
                    ("brace", _) => "{ }",
                    ("equals", _) => "=",
                    ("colon", _) => ":",
                    _ => other,
                });
            }
            if expected.ctor == "opened" && kind == "function" {
                text.push_str(if *word == "fn" { " { return 1; }" } else { ";" });
            }
            let got = match parse_source_program(&text) {
                Ok(program) => {
                    assert_eq!(program.declarations[1].value.name, "n", "{text}");
                    ("opened", starts[1])
                }
                Err(error) => ("refused", error.span.start),
            };
            let at = starts.get(index).copied().unwrap_or(text.len());
            if got != (expected.ctor, at) {
                mismatches.push(format!(
                    "{}: {text}\nLean {expected:?} at {at}\nRust {got:?}: {:?}",
                    row.id,
                    parse_source_program(&text).err()
                ));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} differ; first:\n{}",
        mismatches.len(),
        mismatches[0]
    );
    assert_eq!((rows, opened), (291, 7));
}

/// `MARK` is where the refusal must point.
const MARK: &str = "§";
const MAIN: &str = "fn main() -> i32 { return 0; }";

/// Heads that compiled, or parsed, with something dropped.
const DROPPED: [&str; 15] = [
    "fn main §7 7 () -> i32 effects { } { return 3; }",
    "fn main§<T>() -> i32 effects { } { return 3; }",
    // The frontend's golden source spelled this; no route ever read the binder.
    "fn main§[file_count: Idx<Count<File>>]() -> i32 { return 3; }",
    "fn main§; () -> i32 { return 3; }",
    "fn main §pub () -> i32 { return 3; }",
    // The parameter list of the next function was taken for this one's.
    "fn main §fn other() -> i32 { return 3; }",
    "unsafe extern fn q_f §7 (x: i32) -> unit;",
    "extern fn q_f §<T> (x: i32) -> unit;",
    "extern fn q_f §contract (x: i32) -> unit;",
    "error E §7 7 { A; }",
    "error E §fn a() -> i32 { A; }",
    "resource type R §7 { repr = i32; footprint = x; destructor = d; }",
    "verify scope s §7 { plugin qcore.libevent profile default capabilities { resource_contracts }; }",
    "type A §7 7 = i32;",
    "const C §7 7 : i32 = 0;",
];

fn refusal(source: &str) -> (String, usize) {
    let errors = compile_files(
        &[SourceFile::new("head.qr", source)],
        &CompileOptions::default(),
    )
    .expect_err(source);
    (errors[0].code.to_string(), errors[0].location.column - 1)
}

#[test]
fn what_was_dropped_is_refused_where_it_stands() {
    for marked in DROPPED {
        let source = if marked.contains("main") {
            marked.to_owned()
        } else {
            format!("{marked} {MAIN}")
        };
        let at = source.find(MARK).unwrap();
        let source = source.replace(MARK, "");
        let error = parse_source_program(&source).expect_err(&source);
        assert_eq!(error.span.start, at, "{source}: {}", error.message);
        assert_eq!(refusal(&source), ("Q000".to_owned(), at), "{source}");
    }
}

#[test]
fn the_same_heads_without_the_tokens_compile() {
    for source in [
        "fn main () -> i32 effects { } { return 0; }".to_owned(),
        // A comment and a line break are no tokens.
        "fn main // tail\n  () -> i32 { return 0; }".to_owned(),
        format!("error E {{ A; }} {MAIN}"),
        format!("resource type R {{ repr = i32; footprint = x; destructor = d; }} {MAIN}"),
        format!("type A = i32; {MAIN}"),
        format!("const C: i32 = 0; {MAIN}"),
    ] {
        compile_files(
            &[SourceFile::new("head.qr", &source)],
            &CompileOptions::default(),
        )
        .unwrap_or_else(|errors| panic!("{source}: {errors:?}"));
    }
}

/// Contracts go through the same reader: one stray token after a contracted
/// function's name refuses the whole module, whoever loads it.
#[test]
fn a_contract_with_a_stray_token_after_a_name_does_not_load() {
    const PROGRAM: &str = include_str!("fixtures/extern_calls/scalar_result.qr");
    const CONTRACT: &str = include_str!("fixtures/extern_calls/contracts/buffer_api.qv");
    let compile = |contract: String| {
        let options = CompileOptions {
            extern_contracts: Some([("buffer_api.qv".to_owned(), contract)].into()),
            ..CompileOptions::default()
        };
        compile_files(&[SourceFile::new("head.qr", PROGRAM)], &options)
    };
    assert!(compile(CONTRACT.to_owned()).is_ok());
    for stray in ["7 ", "<T>", "contract "] {
        let head = "extern fn qcore_extern_sum(";
        assert_eq!(CONTRACT.matches(head).count(), 1);
        let contract = CONTRACT.replace(head, &format!("extern fn qcore_extern_sum {stray}("));
        let errors = compile(contract).expect_err(stray);
        assert!(
            errors[0].message.contains("after the function's name"),
            "{stray}: {}",
            errors[0].message
        );
    }
}
