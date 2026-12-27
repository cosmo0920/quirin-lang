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

//! Card AXIS-DECLARATION-GRAMMAR (row R05): `parse_program` and
//! `StaticEnvironment::check_all` compared with the Lean token grammar
//! `QCore.AxisDeclarationGrammar` on shared token lists.
//!
//! Lean proves that its parser accepts exactly the printed declarations and
//! decides every row of `axis_declaration_grammar.vectors.json`. This test
//! spells each row as text and requires the same reading: the token at which
//! the parser stops, or the declarations with their modes and the collected
//! errors. The second test sends the rows through the source frontend, whose
//! rebuilt slice buffer must report the same errors at the original bytes.
//!
//! The lexer is a premise of the Lean theorems. The spelling below puts trivia
//! between all tokens, so it does not test where a token ends.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::{CtorValue, VectorFile, VectorRow};
use qcore_compiler::{
    CheckError, StaticEnvironment, elaborate_source, parse_program, parse_source_program,
};
use qcore_core::ast::{AxisDecl, AxisMode, Declaration, DimensionDecl, DimensionRef};
use std::collections::BTreeMap;

/// Tokens the grammar has no place for; Lean calls each of them `other`.
const OTHERS: [&str; 14] = [
    "7", "1.5", "\"s\"", "'c'", ",", "(", "]", "{", "[|", "|>", "::", "->", "-", "=",
];

/// Whitespace and comments are not tokens.
const TRIVIA: [&str; 3] = [" ", "\n// é ; >\n", "/* dimension é */"];

/// What a row must read as.
#[derive(Debug, PartialEq, Eq)]
enum Reading {
    /// The index of the token the parser stops at; the token count at the end.
    Refused(usize),
    Read(Vec<Declaration>, Vec<(CheckError, usize)>),
}

fn elements<'a>(mut list: CtorValue<'a>, id: &str) -> Vec<CtorValue<'a>> {
    let mut out = Vec::new();
    while list.ctor == "cons" {
        list.expect_arity(2, id);
        out.push(list.arg_ctor(0, id));
        list = list.arg_ctor(1, id);
    }
    assert_eq!(list.ctor, "nil", "{id}");
    out
}

fn expected(row: &VectorRow) -> Reading {
    let id = row.id.as_str();
    let want = row.expected_ctor();
    if want.ctor == "refused" {
        return Reading::Refused(usize::try_from(want.arg_int(0, id)).unwrap());
    }
    assert_eq!(want.ctor, "read", "{id}");
    let axis = |decl: &CtorValue<'_>, dimension: fn(String) -> DimensionRef| {
        Declaration::Axis(AxisDecl {
            name: decl.arg_str(0, id).to_owned(),
            mode: match decl.arg_str(1, id) {
                "credit" => AxisMode::Credit,
                "live" => AxisMode::Live,
                "costTotal" => AxisMode::CostTotal,
                "costPeak" => AxisMode::CostPeak,
                other => panic!("{id}: unknown mode {other}"),
            },
            dimension: dimension(decl.arg_str(2, id).to_owned()),
        })
    };
    let declarations = elements(want.arg_ctor(0, id), id)
        .iter()
        .map(|decl| match decl.ctor {
            "dimension" => Declaration::Dimension(DimensionDecl {
                name: decl.arg_str(0, id).to_owned(),
            }),
            "named" => axis(decl, DimensionRef::Named),
            "count" => axis(decl, DimensionRef::Count),
            other => panic!("{id}: unknown declaration {other}"),
        })
        .collect();
    let errors = elements(want.arg_ctor(1, id), id)
        .iter()
        .map(|error| {
            let name = error.arg_str(0, id).to_owned();
            let kind = match error.ctor {
                "duplicateDimension" => CheckError::DuplicateDimension(name),
                "unknownDimension" => CheckError::UnknownDimension(name),
                "duplicateAxis" => CheckError::DuplicateAxis(name),
                other => panic!("{id}: unknown error {other}"),
            };
            (kind, usize::try_from(error.arg_int(1, id)).unwrap())
        })
        .collect();
    Reading::Read(declarations, errors)
}

/// The row as text, and the byte offset at which each token starts, then the
/// offset of the end.
fn spell(lexemes: &[&str], other: &str, trivia: &str) -> (String, Vec<usize>) {
    let mut text = String::new();
    let mut starts = Vec::new();
    for lexeme in lexemes {
        starts.push(text.len());
        text.push_str(match *lexeme {
            "colon" => ":",
            "semicolon" => ";",
            "plus" => "+",
            "less" => "<",
            "greater" => ">",
            "dot" => ".",
            "other" => other,
            word => word,
        });
        text.push_str(trivia);
    }
    starts.push(text.len());
    (text, starts)
}

fn spellings(lexemes: &[&str]) -> Vec<(String, Vec<usize>)> {
    let others = if lexemes.contains(&"other") {
        &OTHERS[..]
    } else {
        &OTHERS[..1]
    };
    others
        .iter()
        .flat_map(|other| TRIVIA.map(|trivia| spell(lexemes, other, trivia)))
        .collect()
}

fn vectors() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-frontend/tests/vectors/axis_declaration_grammar.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.AxisDeclarationGrammar");
    file
}

fn report(mismatches: &[String], runs: usize) {
    assert!(
        mismatches.is_empty(),
        "{} of {runs} runs differ from Lean; first:\n{}",
        mismatches.len(),
        mismatches[0]
    );
}

#[test]
fn parser_reads_every_token_row_as_lean_does() {
    let file = vectors();
    let (mut mismatches, mut runs, mut tally) = (Vec::new(), 0, BTreeMap::new());
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let want = expected(row);
        let kind = match &want {
            Reading::Refused(_) => "refused",
            Reading::Read(_, errors) if errors.is_empty() => "accepted",
            Reading::Read(..) => "invalid",
        };
        *tally.entry(kind).or_insert(0) += 1;
        for (text, starts) in spellings(&row.str_list("lexemes")) {
            let got = match parse_program(&text) {
                Err(error) => Reading::Refused(
                    starts
                        .iter()
                        .position(|start| *start == error.span.start)
                        .unwrap_or(usize::MAX),
                ),
                Ok(program) => {
                    let errors = StaticEnvironment::check_all(&program)
                        .err()
                        .unwrap_or_default();
                    Reading::Read(program.declarations, errors)
                }
            };
            runs += 1;
            if got != want {
                mismatches.push(format!("{}: {text}\nLean {want:?}\nRust {got:?}", row.id));
            }
        }
    }
    report(&mismatches, runs);
    assert_eq!(
        tally,
        BTreeMap::from([("accepted", 93), ("invalid", 247), ("refused", 1613)])
    );
}

/// The rows the source parser cuts into declarations, through the slice buffer
/// of `elaborate_source`. A constant before, between and after the declarations
/// keeps the buffer's offsets different from the source's. It is a constant and
/// not a function because the source parser reads on past a function's body when
/// a stray token follows it (follow-up `FUNCTION-TAIL-BLOCK-IS-DISCARDED`).
/// `|>` is left out: the pipe pass refuses it before this buffer exists.
#[test]
fn rebuilt_slices_report_lean_errors_at_the_original_bytes() {
    let file = vectors();
    let (mut mismatches, mut runs, mut tally) = (Vec::new(), 0, BTreeMap::new());
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let lexemes = row.str_list("lexemes");
        // An unfinished row would run on into the declaration after it.
        if lexemes.last().is_some_and(|last| *last != "semicolon") {
            continue;
        }
        let want = expected(row);
        for (text, starts) in spellings(&lexemes) {
            if text.contains("|>") {
                continue;
            }
            // `moved` maps token starts to the source. A valid dimension on
            // each side makes the row's slices neither first nor last.
            let mut source =
                String::from("dimension First : Idx + Ordered;\nconst before: i32 = 0; // é\n");
            let mut moved = Vec::new();
            for (index, lexeme) in lexemes.iter().enumerate() {
                moved.push(source.len());
                source.push_str(&text[starts[index]..starts[index + 1]]);
                if *lexeme == "semicolon" {
                    source.push_str(&format!("const after{index}: i32 = 0;\n"));
                }
            }
            source.push_str("dimension Last : Idx + Ordered;\nfn main() -> i32 { return 0; }\n");
            let Ok(program) = parse_source_program(&source) else {
                continue;
            };
            let got = elaborate_source(&program)
                .err()
                .unwrap_or_default()
                .into_iter()
                .filter(|diagnostic| diagnostic.code == "Q016")
                .map(|diagnostic| (diagnostic.span.start, diagnostic.message))
                .collect::<Vec<_>>();
            runs += 1;
            let same = match &want {
                Reading::Refused(position) => {
                    *tally.entry("refused").or_insert(0) += 1;
                    assert!(*position < lexemes.len(), "{}: refused at the end", row.id);
                    // The parser's own message carries offsets; a later pass
                    // adds a second `Q016` where the mode is spelled `quant`.
                    let mut parser = got
                        .iter()
                        .filter(|(_, message)| message.contains(" at bytes "));
                    parser.next().map(|(start, _)| *start) == Some(moved[*position])
                        && parser.next().is_none()
                }
                Reading::Read(_, errors) => {
                    *tally.entry("read").or_insert(0) += 1;
                    let mut first = vec![0];
                    first.extend(
                        (1..lexemes.len()).filter(|index| lexemes[index - 1] == "semicolon"),
                    );
                    let errors = errors
                        .iter()
                        .map(|(error, index)| (moved[first[*index]], error.to_string()))
                        .collect::<Vec<_>>();
                    got == errors
                }
            };
            if !same {
                mismatches.push(format!("{}: {source}\nLean {want:?}\nRust {got:?}", row.id));
            }
        }
    }
    report(&mismatches, runs);
    assert_eq!(tally, BTreeMap::from([("read", 1020), ("refused", 2865)]));
}
