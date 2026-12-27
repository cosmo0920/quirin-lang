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

//! Card AXIS-DECLARATION-VECTORS (row R05): `StaticEnvironment::check_all`
//! compared with the Lean `QCore.SourceValidation.collectErrors` on every
//! declaration list of at most four declarations.
//!
//! `axis_declaration_cases.vectors.json` has one row for each list up to
//! renaming. Lean decides every row and proves that the rows are the whole
//! family and that renaming changes nothing but the names
//! (`QCore.AxisDeclarationCoverage.every_short_list_is_a_row`). That theorem is
//! about the Lean function. The Rust function is therefore run on the lists
//! themselves: every way in which the dimension, axis and `Count` nominal names
//! of a list can coincide, under two spellings whose sort orders are opposite.
//!
//! Not covered: lists of five or more declarations, and other spellings of the
//! names. The rest is a comparison, not a proof about the Rust code.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::{CtorValue, VectorFile};
use qcore_compiler::{CheckError, StaticEnvironment, elaborate_source, parse_source_program};
use qcore_core::ast::{AxisDecl, AxisMode, Declaration, DimensionDecl, DimensionRef, Program};
use std::collections::BTreeMap;
use std::fmt::Write;

const BOUND: usize = 4;

/// One declaration; every number stands for a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Shape {
    Dim(usize),
    Named(usize, usize),
    /// The axis name and, outside the vector rows, the nominal.
    Count(usize, usize),
}

/// One expected error: its name's number and its declaration index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    DuplicateDimension(usize, usize),
    UnknownDimension(usize, usize),
    DuplicateAxis(usize, usize),
}

type Rows = BTreeMap<Vec<Shape>, Vec<Want>>;

/// The elements of a `cons`/`nil` constructor list.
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

fn rows() -> Rows {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-frontend/tests/vectors/axis_declaration_cases.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.AxisDeclarationCases");
    let mut rows = Rows::new();
    for table in &file.tables {
        assert_eq!(table.lean_fn.as_deref(), Some("errorsOf"), "{}", table.name);
        for row in &table.vectors {
            let id = row.id.as_str();
            let number = |value: CtorValue<'_>, index| {
                usize::try_from(value.arg_int(index, id)).expect("a number of the family")
            };
            let list = elements(row.ctor("decls"), id)
                .into_iter()
                .map(|decl| match decl.ctor {
                    "dim" => Shape::Dim(number(decl, 0)),
                    "named" => Shape::Named(number(decl, 0), number(decl, 1)),
                    "count" => Shape::Count(number(decl, 0), 0),
                    other => panic!("{id}: unknown declaration {other}"),
                })
                .collect();
            let want = elements(row.expected_ctor(), id)
                .into_iter()
                .map(|error| {
                    let (name, index) = (number(error, 0), number(error, 1));
                    match error.ctor {
                        "duplicateDimension" => Want::DuplicateDimension(name, index),
                        "unknownDimension" => Want::UnknownDimension(name, index),
                        "duplicateAxis" => Want::DuplicateAxis(name, index),
                        other => panic!("{id}: unknown error {other}"),
                    }
                })
                .collect();
            assert!(rows.insert(list, want).is_none(), "{id}: repeated row");
        }
    }
    assert_eq!(rows.len(), 2122);
    rows
}

/// Appends to `out` every list of `left` more declarations over one pool of
/// names. A number not used yet is always the next one, so each pattern of
/// coinciding names is visited once.
fn every_list(left: usize, used: usize, list: &mut Vec<Shape>, out: &mut Vec<Vec<Shape>>) {
    if left == 0 {
        out.push(list.clone());
        return;
    }
    for first in 0..=used {
        let after = used.max(first + 1);
        list.push(Shape::Dim(first));
        every_list(left - 1, after, list, out);
        list.pop();
        for second in 0..=after {
            for decl in [Shape::Named(first, second), Shape::Count(first, second)] {
                list.push(decl);
                every_list(left - 1, after.max(second + 1), list, out);
                list.pop();
            }
        }
    }
}

/// The vector row of `list`, with the names its dimension and axis numbers
/// stand for: dimension names and axis names are numbered separately, in order
/// of first use, and nominals are dropped.
fn case_of(list: &[Shape]) -> (Vec<Shape>, Vec<usize>, Vec<usize>) {
    fn number(names: &mut Vec<usize>, name: usize) -> usize {
        names
            .iter()
            .position(|seen| *seen == name)
            .unwrap_or_else(|| {
                names.push(name);
                names.len() - 1
            })
    }
    let (mut dims, mut axes) = (Vec::new(), Vec::new());
    let case = list
        .iter()
        .map(|decl| match *decl {
            Shape::Dim(d) => Shape::Dim(number(&mut dims, d)),
            Shape::Named(x, d) => Shape::Named(number(&mut axes, x), number(&mut dims, d)),
            Shape::Count(x, _) => Shape::Count(number(&mut axes, x), 0),
        })
        .collect();
    (case, dims, axes)
}

const MODES: [AxisMode; 4] = [
    AxisMode::Credit,
    AxisMode::Live,
    AxisMode::CostTotal,
    AxisMode::CostPeak,
];

fn declaration(decl: Shape, mode: AxisMode, name: &dyn Fn(usize) -> String) -> Declaration {
    let axis = |x, dimension| {
        Declaration::Axis(AxisDecl {
            name: name(x),
            mode,
            dimension,
        })
    };
    match decl {
        Shape::Dim(d) => Declaration::Dimension(DimensionDecl { name: name(d) }),
        Shape::Named(x, d) => axis(x, DimensionRef::Named(name(d))),
        Shape::Count(x, n) => axis(x, DimensionRef::Count(name(n))),
    }
}

/// What an accepted program's environment must be: all of its declarations.
fn environment(program: &Program) -> StaticEnvironment {
    let mut environment = StaticEnvironment::default();
    for declaration in &program.declarations {
        match declaration {
            Declaration::Dimension(decl) => {
                environment.dimensions.insert(decl.name.clone());
            }
            Declaration::Axis(decl) => {
                environment.axes.insert(decl.name.clone(), decl.clone());
            }
        }
    }
    environment
}

#[test]
fn check_all_matches_lean_on_every_short_declaration_list() {
    let rows = rows();
    let mut lists = Vec::new();
    for length in 0..=BOUND {
        every_list(length, 0, &mut Vec::new(), &mut lists);
    }
    // Bell-number count of the coincidence patterns, lengths 0 to 4.
    assert_eq!(lists.len(), 1 + 5 + 82 + 2343 + 99_607);

    let spellings: [&dyn Fn(usize) -> String; 2] =
        [&|name| format!("n{name}"), &|name| format!("n{}", 9 - name)];
    let mut mismatches = Vec::new();
    let mut reached = BTreeMap::new();
    let mut accepted = 0;
    for (serial, list) in lists.iter().enumerate() {
        let (case, dims, axes) = case_of(list);
        let want = &rows[&case];
        *reached.entry(case).or_insert(0) += 1;
        accepted += usize::from(want.is_empty());
        for name in spellings {
            let program = Program {
                declarations: list
                    .iter()
                    .enumerate()
                    .map(|(index, decl)| declaration(*decl, MODES[(serial + index) % 4], name))
                    .collect(),
            };
            let want = if want.is_empty() {
                Ok(environment(&program))
            } else {
                Err(want
                    .iter()
                    .map(|error| match *error {
                        Want::DuplicateDimension(d, index) => {
                            (CheckError::DuplicateDimension(name(dims[d])), index)
                        }
                        Want::UnknownDimension(d, index) => {
                            (CheckError::UnknownDimension(name(dims[d])), index)
                        }
                        Want::DuplicateAxis(x, index) => {
                            (CheckError::DuplicateAxis(name(axes[x])), index)
                        }
                    })
                    .collect::<Vec<_>>())
            };
            let got = StaticEnvironment::check_all(&program);
            let first = StaticEnvironment::check_located(&program);
            if got != want || first != want.clone().map_err(|errors| errors[0].clone()) {
                mismatches.push(format!("{program}Lean {want:?}\nRust {got:?}, {first:?}"));
            }
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} runs differ from Lean; first:\n{}",
        mismatches.len(),
        2 * lists.len(),
        mismatches[0]
    );
    assert_eq!(reached.len(), rows.len(), "a vector row no list reaches");
    assert_eq!(accepted, ACCEPTED_LISTS);
}

/// Lists of the enumeration that Lean accepts.
const ACCEPTED_LISTS: usize = 5383;

/// The same rows from source text: each expected error is one `Q016` whose span
/// is exactly the text of the declaration at its index. A function stands
/// before each declaration, so an index into all declarations would be wrong.
#[test]
fn source_diagnostics_name_the_declaration_lean_names() {
    let mut mismatches = Vec::new();
    let mut reported = 0;
    let rows = rows();
    for (list, want) in &rows {
        // A repeated name is also a `Q010` of name resolution, not read here.
        let dim = |d: usize| format!("D{d}");
        let axis = |x: usize| format!("X{x}");
        let mut source = String::new();
        let mut texts = Vec::new();
        for (index, decl) in list.iter().enumerate() {
            let mode = MODES[index % 4];
            let text = match *decl {
                Shape::Dim(d) => format!("dimension {} : Idx + Ordered;", dim(d)),
                Shape::Named(x, d) => format!("quant axis {} : {mode}<{}>;", axis(x), dim(d)),
                Shape::Count(x, _) => format!("quant axis {} : {mode}<Count<Fd>>;", axis(x)),
            };
            writeln!(
                source,
                "fn f{index}() -> i32 {{ return 0; }} // é {index}\n{text}"
            )
            .unwrap();
            texts.push(text);
        }
        source.push_str("fn main() -> i32 { return 0; }\n");
        let program =
            parse_source_program(&source).unwrap_or_else(|error| panic!("{error:?}\n{source}"));
        let got = elaborate_source(&program)
            .err()
            .unwrap_or_default()
            .into_iter()
            .filter(|diagnostic| diagnostic.code == "Q016")
            .map(|diagnostic| {
                (
                    diagnostic.span.start,
                    diagnostic.span.end,
                    diagnostic.message,
                )
            })
            .collect::<Vec<_>>();
        let mut starts = Vec::new();
        let mut offset = 0;
        for text in &texts {
            offset += source[offset..].find(text.as_str()).expect("written above");
            starts.push(offset);
            offset += text.len();
        }
        let want = want
            .iter()
            .map(|error| {
                let (message, index) = match *error {
                    Want::DuplicateDimension(d, index) => {
                        (format!("duplicate dimension `{}`", dim(d)), index)
                    }
                    Want::UnknownDimension(d, index) => {
                        (format!("unknown dimension `{}`", dim(d)), index)
                    }
                    Want::DuplicateAxis(x, index) => {
                        (format!("duplicate quant axis `{}`", axis(x)), index)
                    }
                };
                (starts[index], starts[index] + texts[index].len(), message)
            })
            .collect::<Vec<_>>();
        reported += want.len();
        if got != want {
            mismatches.push(format!("{source}Lean {want:?}\nRust {got:?}"));
        }
    }
    assert!(
        mismatches.is_empty(),
        "{} of {} sources differ from Lean; first:\n{}",
        mismatches.len(),
        rows.len(),
        mismatches[0]
    );
    assert_eq!(reported, REPORTED_ERRORS);
}

/// Errors over all rows of the vector file.
const REPORTED_ERRORS: usize = 6133;
