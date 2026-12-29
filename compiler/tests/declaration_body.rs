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
//! Follow-up `SOURCE-DECLARATION-BODY-TOKENS-UNREAD` (row R07): no token inside
//! a constant, a type alias, an error type, a resource type or an extern
//! function's clauses, before an `if` condition, or between parameters is
//! dropped, and, by follow-up `SOURCE-STATEMENT-HEAD-TOKENS-UNREAD`, none in a
//! statement's head (whole programs: `statement_heads.rs`).
//!
//! `SourceParser` used to look for one symbol or word it needed and to skip the
//! rest, so `const C: i32 7 7 = 0;` compiled. The first test compares the parser
//! with `QCore.DeclarationBody` on shared item lists; the others are whole
//! programs.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::VectorFile;
use qcore_compiler::{CompileOptions, SourceFile, compile_files, parse_source_program};

/// The text before a form's first item and after its last.
fn frame(kind: &str) -> (&'static str, &'static str) {
    match kind {
        "constant" => ("const n", ""),
        "alias" => ("type n", ""),
        "error" => ("error n", ""),
        "resource" => ("resource type n", ""),
        "externTail" => ("extern fn n() -> unit", ""),
        "parameters" => ("extern fn n", " -> unit;"),
        "condition" => ("fn n() -> unit { if", " { } }"),
        "statement" => ("fn n() -> unit {", " ; }"),
        "drop" => ("fn n() -> unit { drop", " }"),
        "move" => ("fn n() -> unit { move", " }"),
        "discharge" => ("fn n() -> unit { discharge", " }"),
        "block" => ("fn n() -> unit { unsafe", " }"),
        "region" => ("fn n() -> unit { error region", " catch (E) { } }"),
        "scope" => ("fn n() -> unit { thread scope", " }"),
        "lock" => ("fn n() -> unit { with lock", " }"),
        "loop" => ("fn n() -> unit { for", " }"),
        other => panic!("kind {other}"),
    }
}

/// How an item is written; several spellings of one item must read alike.
fn spellings(kind: &str, item: &str) -> &'static [&'static str] {
    match item {
        "word" if kind == "parameters" => &["x: i32", "y: own<Pair<i32, i32>> use one"],
        "word" => &["n", "const"],
        "integer" => &["7"],
        "literal" => &["\"s\"", "1.5"],
        "quant" => &["quant<n where n := 2>", "quant[| n where 2 > 1 |]"],
        "block" => &["{ }", "{ requires a > 0; }"],
        "operator" => &["+", "=="],
        "other" => &["::", "?"],
        "dot" => &["."],
        "asWord" => &["as"],
        "epoch" => &["epoch"],
        "inWord" => &["in"],
        "share" => &["share"],
        "under" => &["under"],
        "body" => &["{ }", "{ n(); { } }"],
        "colon" => &[":"],
        "equals" => &["="],
        "semicolon" => &[";"],
        "comma" => &[","],
        "less" => &["<"],
        "greater" => &[">"],
        "leftParen" => &["("],
        "rightParen" => &[")"],
        "leftBrace" => &["{"],
        "rightBrace" => &["}"],
        "leftBracket" => &["["],
        "rightBracket" => &["]"],
        "ampersand" => &["&"],
        "star" => &["*"],
        "minus" => &["-"],
        "bang" => &["!"],
        "arrow" => &["->"],
        "apostrophe" => &["'"],
        "repr" => &["repr"],
        "state" => &["state"],
        "footprint" => &["footprint"],
        "destructor" => &["destructor"],
        "copy" => &["copy"],
        "move" => &["move"],
        "noexcept" => &["noexcept"],
        "use" => &["use"],
        "effects" => &["effects"],
        "contract" => &["contract"],
        "fn" => &["fn"],
        other => panic!("item {other}"),
    }
}

const BEFORE: &str = "fn before() -> i32 { return 1; }\n";

#[test]
fn the_parser_reads_every_form_as_lean_does() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-frontend/tests/vectors/declaration_body.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.DeclarationBody");
    let (mut rows, mut read, mut mismatches) = (0, 0, Vec::new());
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let kind = row.str("kind");
        // The route reads this form, not the parser: `statement_heads.rs`.
        if kind == "taskLocal" {
            continue;
        }
        let items = row.str_list("items");
        let expected = row.expected_ctor();
        let index = usize::try_from(expected.arg_int(0, &row.id)).unwrap();
        rows += 1;
        read += usize::from(expected.ctor == "read");
        let (before, after) = frame(kind);
        for variant in 0..3 {
            let mut text = format!("{BEFORE}{before}");
            let mut starts = Vec::new();
            for item in &items {
                text.push(' ');
                starts.push(text.len());
                let spelled = spellings(kind, item);
                text.push_str(spelled[variant % spelled.len()]);
            }
            let end = text.len();
            text.push_str(after);
            let got = match parse_source_program(&text) {
                Ok(program) => {
                    assert_eq!(program.declarations[1].value.name, "n", "{text}");
                    ("read", None)
                }
                Err(error) => ("refused", Some(error.span.start)),
            };
            let want = match expected.ctor {
                "read" => ("read", None),
                _ => (
                    "refused",
                    // What follows the last item, when the form stops there.
                    Some(
                        starts
                            .get(index)
                            .copied()
                            .unwrap_or_else(|| end + after.len() - after.trim_start().len()),
                    ),
                ),
            };
            if got != want {
                mismatches.push(format!(
                    "{}: {text}\nLean {expected:?} {want:?}\nRust {got:?}: {:?}",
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
    assert_eq!((rows, read), (2676, 190));
}

/// `MARK` is where the refusal must point.
const MARK: &str = "§";
const MAIN: &str = "fn main() -> i32 { return 0; }";
const EXTERN: &str = "#import std.extern;";

/// Programs that compiled with something dropped. The first ten are the six
/// measured forms.
const DROPPED: [&str; 40] = [
    "const C: i32 §7 7 = 0;",
    "const C: i32 = 0 §7 7;",
    "type R = §7 7 fn;",
    "type R = i32 §7;",
    "error E { A §7 7; }",
    "error E { §7 A; }",
    "resource type R { repr = i32; §7 7 footprint = x; destructor = d; }",
    "resource type R { repr = i32 §7; footprint = x; destructor = d; }",
    "fn main() -> i32 { if §7 7 (true) { return 0; } return 0; }",
    "fn main() -> i32 { if (true) { return 0; } else if §7 (false) { return 0; } return 0; }",
    // Something else in the place of a type or a value.
    "const C: §7 = 0;",
    "const C: §= 0;",
    "const C: i32 = §;",
    "const C: i32 = 0 §= 0;",
    "const C: i32 = §fn other() -> i32 { return 1; } ;",
    "type R = §;",
    "type R = i32 §= i32;",
    "type R = own<7 §7>;",
    "type R = own<§,>;",
    "type R = (i32 §i32);",
    // The variants of an error type.
    "error E { A §B; }",
    "error E { A; §; }",
    "error E { A(§7 7); }",
    "error E { A { §7 7 }; }",
    "error E { A { code: i32 §7 }; }",
    // The members of a resource type.
    "resource type R { repr §footprint destructor }",
    "resource type R { repr = i32; §repr = i64; footprint = x; destructor = d; }",
    "resource type R { repr = i32; footprint = x; destructor = d; §other = 7 7; }",
    "resource type R { repr = i32; footprint = { a = 1 §7 }; destructor = d; }",
    "resource type R { repr = i32; footprint = x; destructor = d noexcept §noexcept; }",
    // The clauses of an extern function.
    "#import std.extern; extern fn f() -> i32 effects { io } §7 7;",
    "#import std.extern; extern fn f() -> i32 effects §7 7;",
    "#import std.extern; extern fn f() -> i32 effects { } §effects { };",
    "#import std.extern; extern fn f() -> i32 effects { §7 7 };",
    "#import std.extern; extern fn f() -> i32 effects { io §mut };",
    "#import std.extern; extern fn f() -> i32 contract { requires true; } §7 7;",
    // A comma that follows no parameter.
    "#import std.extern; extern fn f(a: i32,§,b: i32) -> i32;",
    "#import std.extern; extern fn f(§,) -> i32;",
    "fn main(§,) -> i32 { return 0; }",
    "fn main() -> i32 { return 0; } fn g(a: i32,§, b: i32) -> i32 { return 0; }",
];

fn compile(source: &str) -> Result<String, (String, usize)> {
    compile_files(
        &[SourceFile::new("body.qr", source)],
        &CompileOptions::default(),
    )
    .map(|module| module.c_source.expect("emitted C"))
    .map_err(|errors| (errors[0].code.to_string(), errors[0].location.column - 1))
}

#[test]
fn what_was_dropped_is_refused_where_it_stands() {
    for marked in DROPPED {
        let source = if marked.contains("fn main") {
            marked.to_owned()
        } else {
            format!("{marked} {MAIN}")
        };
        let at = source.find(MARK).unwrap();
        let source = source.replace(MARK, "");
        let error = parse_source_program(&source).expect_err(&source);
        assert_eq!(error.span.start, at, "{source}: {}", error.message);
        assert_eq!(compile(&source), Err(("Q000".to_owned(), at)), "{source}");
    }
}

#[test]
fn the_same_forms_without_the_tokens_compile() {
    let plain = compile(MAIN).unwrap();
    for declaration in [
        "const C: i32 = 0;",
        "const C: i32 = -(1 + 2) * D; const D: i32 = 1;",
        "const C: f64 = 1.5;",
        "type R = result<i32, { E }>;",
        "type R = borrow<'scope, const, File>;",
        "type R = fn(i32, (i32, i32)) -> own<array<u8, 16>>;",
        "type R = quant<credit, { slots = 1 }>; quant axis slots : credit<Count<Slot>>; \
         dimension Slot : Idx + Ordered;",
        "error E { }",
        "error E { A; B(own<Buffer>); C { code: i32, }; }",
        "resource type R { repr = i32; footprint = x; destructor = d; }",
        "resource type R { repr: ptr<mut, u8>; state: Open; footprint: { a = 1, b = n }; \
         destructor: d noexcept; copy: forbidden; move: allowed; }",
        "extern fn f(a: i32,) -> i32 effects { io, throws<E> } contract { requires true; };",
        "extern fn f() -> i32 contract { requires true; } effects { };",
        "const /* 7 7 */ C: i32 = 0;",
    ] {
        let source = if declaration.contains("extern") {
            format!("{EXTERN} {declaration} {MAIN}")
        } else {
            format!("{declaration} {MAIN}")
        };
        let emitted = compile(&source).unwrap_or_else(|error| panic!("{source}: {error:?}"));
        if !declaration.starts_with("error") {
            assert_eq!(emitted, plain, "{source}");
        }
    }
    compile("fn main() -> i32 { if (true) { return 0; } else if (false) { return 1; } return 0; }")
        .unwrap();
}

/// A module that ends inside a form names the form, not the file's first word.
#[test]
fn an_unfinished_form_and_a_missing_member_are_named() {
    for (source, at, message) in [
        ("const C: i32 = 0", 16, "the declaration is not finished"),
        (
            "module contract; extern fn f() -> i32",
            17,
            "statement or declaration requires `;`",
        ),
        (
            "module contract; extern fn f() -> i32 effects { io }",
            52,
            "the declaration is not finished",
        ),
        (
            "resource type R { repr = i32; destructor = d; }",
            46,
            "resource type requires `footprint` member",
        ),
    ] {
        let error = parse_source_program(source).expect_err(source);
        assert_eq!((error.span.start, error.message.as_str()), (at, message));
    }
}

/// Follow-up `SOURCE-CONTRACT-SIGNATURE-TYPES-UNREAD` (row R07): malformed,
/// trailing, or unknown tokens inside a contract signature's parameter or
/// result types are refused at their exact span by both the parser and the
/// compiler driver.
#[test]
fn contract_signature_malformed_and_trailing_types_are_refused_at_exact_span() {
    for marked in [
        "module contract; extern fn f(p: §7 7) -> unit;",
        "module contract; extern fn f(p: ptr<7 §const, u8>) -> unit;",
        "module contract; extern fn f() -> §7 unit;",
        "module contract; extern fn f() -> unit §7;",
        "module contract; extern fn f(p: i32 §7) -> unit;",
        "module contract; extern fn f(p: ptr<mut, u8> §7) -> unit;",
        "module contract; extern fn f(p: ptr<mut, u8> §7 use one) -> unit;",
        "module contract; extern fn f(p: ptr<mut, u8> §7 as idx n) -> unit;",
        "module contract; extern fn f(p: own<§,>) -> unit;",
        "module contract; extern fn f(p: own<i32§) -> unit;",
        "module contract; extern fn f(p: own<i32>§>) -> unit;",
        "module contract; extern fn f() -> own<7 §7>;",
        "module contract; extern fn f() -> unit §7 contract { requires true; };",
        "module contract; extern fn f() -> unit §7 effects { io };",
        "module contract; extern fn f(cb: fn(i32 §i32) -> i32) -> unit;",
        "module contract; extern fn f(p: (i32, §)) -> unit;",
        "module contract; extern fn f(p: ptr<const, u8>§::x) -> unit;",
        "module contract; extern fn f(p: c\"struct s\" §7) -> unit;",
        "module contract; extern fn f(p: §\"struct s\") -> unit;",
        "module contract; extern fn f(p: c §7) -> unit;",
        "module contract; extern fn f(p: ptr<const, c\"struct s\" §7>) -> unit;",
        "module contract; extern fn f() -> c\"struct s\" §7;",
        "module contract; extern fn f(p: u8, v: quant variant V(p§, p)) -> unit;",
        "module contract; extern fn f(p: u8, v: quant variant V(p) §7) -> unit;",
        "module contract; extern fn f(p: u8, v: quant variant §7(p)) -> unit;",
        "module contract; extern fn f(p: u8, v: quant variant V§) -> unit;",
        "module contract; extern fn f(p: u8, v: quant variant V(§7)) -> unit;",
    ] {
        let at = marked.find(MARK).unwrap();
        let source = marked.replace(MARK, "");
        let error = parse_source_program(&source).expect_err(&source);
        assert_eq!(error.span.start, at, "{source}: {}", error.message);
        let driver_err = compile_files(
            &[SourceFile::new("contract.qv", &source)],
            &CompileOptions::default(),
        )
        .expect_err(&source);
        assert_eq!(
            (
                driver_err[0].code.to_string(),
                driver_err[0].location.column - 1
            ),
            ("Q000".to_owned(), at),
            "{source}"
        );
    }
}

/// Valid contract signature types remain admitted by both `parse_source_program`
/// and `compile_files`.
#[test]
fn contract_signature_valid_types_are_admitted() {
    for source in [
        "module contract; extern fn f(p: i32, q: u8, n: usize, x: f64, b: bool) -> unit;",
        "module contract; extern fn f(p: ptr<mut, u8>, q: ptr<const, u8>) -> ptr<mut, ptr<mut, u8>>;",
        "module contract; extern fn f(p: own<Buffer>, b: borrow<'scope, const, File>) -> result<i32, { E }>;",
        "module contract; extern fn f(a: array<u8, 16>, r: *u8, t: (i32, u64)) -> [u8];",
        "module contract; extern fn f(cb: fn(i32, ptr<mut, u8>) -> i32) -> fn() -> unit;",
        "module contract; extern fn f() -> !;",
        "module contract; extern fn f(n: usize as idx k use one) -> unit;",
        "module contract; extern fn f(p: ptr<mut, u8>) -> ptr<mut, u8> effects { io } contract { requires true; };",
        "module contract; #import std.extern.unsafe; unsafe extern fn f(p: ptr<mut, u8>) -> unit;",
    ] {
        parse_source_program(source).unwrap_or_else(|err| panic!("{source}: {err}"));
        compile_files(
            &[SourceFile::new("contract.qv", source)],
            &CompileOptions::default(),
        )
        .unwrap_or_else(|errs| panic!("{source}: {errs:?}"));
    }
    parse_source_program(
        "module contract; extern fn f(credit: quant<n where n := 5> use one) -> quant<credit, { slots = 1 }>;",
    )
    .unwrap();
    // Two forms that are no name with arguments: an imported struct, by value and
    // behind a pointer, and a delayed quant variant of an earlier parameter.
    for source in [
        "module contract; extern fn f(p: ptr<const, c\"struct s\">, n: u32) -> c\"struct s\";",
        "module library; fn f(p: ptr<mut, u8>, v: quant variant V(p)) -> i32 { return 0; }",
        "module contract; extern fn f(p: ptr<mut, u8>, v: quant variant V(p) use one) -> unit;",
    ] {
        parse_source_program(source).unwrap_or_else(|err| panic!("{source}: {err}"));
    }
}
