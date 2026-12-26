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

//! Card SCALAR-CALLS-TYPE-SOUNDNESS: the `source.scalar-calls.v1` checker and
//! evaluator bound to `QCore.ScalarCallsTyping.decideCase`, for which Lean proves
//! type soundness.
//!
//! Each row of `scalar_calls_typing.vectors.json` is a program of the fragment,
//! an entry and its arguments. Lean decides every row in
//! `QCore.Vectors.ScalarCallsTypingVectors`. This test requires, row by row:
//!
//! * `scalar_calls::check_for_target` accepts exactly the rows Lean accepts, and
//!   `invoke` ends as Lean's `invoke` does;
//! * the program with every function declaring `throws<ArithmeticError>` and
//!   every call propagated raises the very variant Lean names, which the
//!   non-throwing route's refusal text does not separate;
//! * rendered to source, the program lowers to the same `Program`, and the whole
//!   compiler accepts or refuses it as Lean does.
//!
//! What this does **not** establish: that the Rust functions compute the Lean
//! ones outside these rows (a sample, not a proof), or anything about the
//! emitted C.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;

use decision_vectors::{CtorValue, VectorFile, VectorRow};
use qcore_compiler::{
    CompileOptions, SourceExecutionProfile, SourceFile, compile_files_for_target,
};
use qcore_core::cfg::ExecutionOutcome;
use qcore_core::scalar_calls::{
    self as sc, Block, End, Expr, Function, Op, Outcome, Program, Refusal, Statement, Type,
};
use qcore_core::scalar_types::{ArithmeticError, Cmp, PointerWidth, RecordedTarget, ScalarType};
use qcore_frontend::{frontend::parse_source_program, source_scalar_calls};
use std::collections::{BTreeMap, BTreeSet};

/// The elements of a `cons`/`nil` list of constructors.
fn elements<'a>(mut list: CtorValue<'a>, id: &str) -> Vec<CtorValue<'a>> {
    let mut out = Vec::new();
    while list.ctor == "cons" {
        out.push(list.arg_ctor(0, id));
        list = list.arg_ctor(1, id);
    }
    assert_eq!(list.ctor, "nil", "{id}");
    out
}

fn integers(mut list: CtorValue<'_>, id: &str) -> Vec<i128> {
    let mut out = Vec::new();
    while list.ctor == "cons" {
        out.push(list.arg_int(0, id));
        list = list.arg_ctor(1, id);
    }
    out
}

fn option<'a>(value: CtorValue<'a>, id: &str) -> Option<CtorValue<'a>> {
    (value.ctor == "some").then(|| value.arg_ctor(0, id))
}

fn index(value: i128) -> usize {
    usize::try_from(value).expect("a natural index")
}

fn scalar(name: &str) -> ScalarType {
    ScalarType::parse(name).unwrap_or_else(|| panic!("unknown scalar {name}"))
}

fn ty(value: CtorValue<'_>, id: &str) -> Type {
    match value.ctor {
        "unit" => Type::Unit,
        "scalar" => Type::Scalar(scalar(value.arg_str(0, id))),
        other => panic!("{id}: unknown type {other}"),
    }
}

fn expr(value: CtorValue<'_>, id: &str) -> Expr {
    let sub = |i| Box::new(expr(value.arg_ctor(i, id), id));
    match value.ctor {
        "int" => Expr::Literal(value.arg_int(0, id)),
        "bool" => Expr::Bool(value.arg_bool(0, id)),
        "slot" => Expr::Local(index(value.arg_int(0, id))),
        "neg" => Expr::Neg(sub(0)),
        "binary" => {
            let op = match value.arg_str(0, id) {
                "add" => Op::Add,
                "sub" => Op::Sub,
                "mul" => Op::Mul,
                "div" => Op::Div,
                "rem" => Op::Rem,
                other => panic!("{id}: unknown operation {other}"),
            };
            Expr::Binary(op, sub(1), sub(2))
        }
        "compare" => {
            let cmp = match value.arg_str(0, id) {
                "eq" => Cmp::Eq,
                "ne" => Cmp::Ne,
                "lt" => Cmp::Lt,
                "le" => Cmp::Le,
                "gt" => Cmp::Gt,
                "ge" => Cmp::Ge,
                other => panic!("{id}: unknown comparison {other}"),
            };
            Expr::Compare(cmp, sub(1), sub(2))
        }
        "convert" => Expr::Convert(sub(0), scalar(value.arg_str(1, id))),
        "call" => Expr::Call(
            index(value.arg_int(0, id)),
            elements(value.arg_ctor(1, id), id)
                .into_iter()
                .map(|arg| expr(arg, id))
                .collect(),
        ),
        other => panic!("{id}: unknown expression {other}"),
    }
}

fn plain(parameters: Vec<Type>, result: Type, statements: Vec<Statement>, end: End) -> Function {
    Function {
        declared_io: None,
        throws: false,
        float_effects: BTreeSet::new(),
        declares_mut: false,
        parameters,
        result,
        body: Block { statements, end },
    }
}

fn program(row: &VectorRow) -> Program {
    let id = row.id.as_str();
    let functions = elements(row.ctor("program"), id)
        .into_iter()
        .map(|f| {
            let statements = elements(f.arg_ctor(2, id), id)
                .into_iter()
                .map(|s| match s.ctor {
                    "bind" => Statement::Let(
                        option(s.arg_ctor(0, id), id).map(|t| ty(t, id)),
                        expr(s.arg_ctor(1, id), id),
                    ),
                    "discard" => Statement::Evaluate(expr(s.arg_ctor(0, id), id)),
                    other => panic!("{id}: unknown statement {other}"),
                })
                .collect();
            plain(
                elements(f.arg_ctor(0, id), id)
                    .into_iter()
                    .map(|t| ty(t, id))
                    .collect(),
                ty(f.arg_ctor(1, id), id),
                statements,
                End::Return(option(f.arg_ctor(3, id), id).map(|e| expr(e, id))),
            )
        })
        .collect();
    Program {
        functions,
        records: Vec::new(),
    }
}

fn target(row: &VectorRow) -> Option<RecordedTarget> {
    let width = option(row.ctor("target"), &row.id)?;
    Some(RecordedTarget {
        pointer_width: match width.ctor {
            "w32" => PointerWidth::W32,
            "w64" => PointerWidth::W64,
            other => panic!("{}: unknown width {other}", row.id),
        },
        triple: "vector-target".into(),
        compiler: "none".into(),
    })
}

/// `QCore.ScalarCallsTyping.Outcome`, without the three the compiler never shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    Refused,
    BadArguments,
    Unit,
    Value(i128),
    Fault(ArithmeticError),
}

fn expected(row: &VectorRow) -> Decision {
    let value = row.expected_ctor();
    match value.ctor {
        "refused" => Decision::Refused,
        "badArguments" => Decision::BadArguments,
        "unit" => Decision::Unit,
        "value" => Decision::Value(value.arg_int(0, &row.id)),
        "fault" => Decision::Fault(match value.arg_str(0, &row.id) {
            "overflow" => ArithmeticError::Overflow,
            "divisionByZero" => ArithmeticError::DivisionByZero,
            "outOfRange" => ArithmeticError::OutOfRange,
            other => panic!("{}: unknown fault {other}", row.id),
        }),
        other => panic!("{}: undecided row {other}", row.id),
    }
}

/// Whether a run's refusal is the one `want` names. The text of a refused
/// operation does not say which of its two faults happened; the throwing twin
/// compares that.
fn refusal_names(refusal: &Refusal, want: Decision) -> bool {
    let text = refusal.message.as_str();
    match want {
        Decision::BadArguments => {
            text == "argument count mismatch" || text.contains("is not a value of")
        }
        Decision::Fault(ArithmeticError::Overflow) => {
            text.ends_with("arithmetic overflow")
                || text.ends_with("arithmetic overflow or division by zero")
        }
        Decision::Fault(ArithmeticError::DivisionByZero) => {
            text.ends_with("arithmetic overflow or division by zero")
        }
        Decision::Fault(ArithmeticError::OutOfRange) => {
            text.starts_with("conversion of") && text.ends_with("is out of range")
        }
        Decision::Refused | Decision::Unit | Decision::Value(_) => false,
    }
}

fn agrees(run: &Result<Outcome, Refusal>, want: Decision) -> bool {
    match run {
        Ok(Outcome::Value(None)) => want == Decision::Unit,
        Ok(Outcome::Value(Some(value))) => want == Decision::Value(*value),
        Ok(Outcome::Raised(_) | Outcome::Record(_)) => false,
        Err(refusal) => refusal_names(refusal, want),
    }
}

/// Every call propagated with `?`.
fn propagated(e: &Expr) -> Expr {
    let sub = |e: &Expr| Box::new(propagated(e));
    match e {
        Expr::Neg(x) => Expr::Neg(sub(x)),
        Expr::Binary(op, a, b) => Expr::Binary(*op, sub(a), sub(b)),
        Expr::Compare(cmp, a, b) => Expr::Compare(*cmp, sub(a), sub(b)),
        Expr::Convert(x, to) => Expr::Convert(sub(x), *to),
        Expr::Call(f, args) => Expr::Try(Box::new(Expr::Call(
            *f,
            args.iter().map(propagated).collect(),
        ))),
        other => other.clone(),
    }
}

fn throwing(program: &Program) -> Program {
    let mut twin = program.clone();
    for function in &mut twin.functions {
        function.throws = true;
        for statement in &mut function.body.statements {
            if let Statement::Let(_, e) | Statement::Evaluate(e) = statement {
                *e = propagated(e);
            }
        }
        if let End::Return(Some(e)) = &mut function.body.end {
            *e = propagated(e);
        }
    }
    twin
}

fn text(e: &Expr) -> String {
    match e {
        Expr::Literal(n) => format!("({n})"),
        Expr::Bool(b) => b.to_string(),
        Expr::Local(i) => format!("x{i}"),
        Expr::Neg(x) => format!("(-({}))", text(x)),
        Expr::Binary(op, a, b) => {
            let op = match op {
                Op::Add => "+",
                Op::Sub => "-",
                Op::Mul => "*",
                Op::Div => "/",
                Op::Rem => "%",
            };
            format!("({} {op} {})", text(a), text(b))
        }
        Expr::Compare(cmp, a, b) => format!("({} {} {})", text(a), cmp.c_operator(), text(b)),
        Expr::Convert(x, to) => format!("({} as {to})", text(x)),
        Expr::Call(f, args) => {
            let args = args.iter().map(text).collect::<Vec<_>>();
            format!("f{f}({})", args.join(", "))
        }
        other => panic!("outside the fragment: {other:?}"),
    }
}

/// The program as source text; slot `i` is `xi` and function `i` is `fi`.
fn render(program: &Program, library: bool) -> String {
    let mut out = String::from(if library { "module library;\n" } else { "" });
    for (id, function) in program.functions.iter().enumerate() {
        let parameters = function
            .parameters
            .iter()
            .enumerate()
            .map(|(slot, ty)| format!("x{slot}: {ty}"))
            .collect::<Vec<_>>();
        out += &format!(
            "fn f{id}({}) -> {} {{ ",
            parameters.join(", "),
            function.result
        );
        let mut slot = parameters.len();
        for statement in &function.body.statements {
            match statement {
                Statement::Let(annotation, e) => {
                    let annotation = annotation.map_or(String::new(), |ty| format!(": {ty}"));
                    out += &format!("let x{slot}{annotation} = {}; ", text(e));
                    slot += 1;
                }
                Statement::Evaluate(e) => out += &format!("{}; ", text(e)),
                other => panic!("outside the fragment: {other:?}"),
            }
        }
        out += &match &function.body.end {
            End::Return(Some(e)) => format!("return {}; }}\n", text(e)),
            End::Return(None) => "return; }\n".into(),
            other => panic!("outside the fragment: {other:?}"),
        };
    }
    out
}

fn vectors() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/scalar_calls_typing.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.ScalarCallsTyping");
    file
}

fn report(mismatches: &[String], rows: usize) {
    assert!(
        mismatches.is_empty(),
        "{} of {rows} rows differ from the Lean decision; first:\n{}",
        mismatches.len(),
        mismatches[0]
    );
}

#[test]
fn checker_and_evaluator_match_the_lean_decision() {
    let file = vectors();
    let mut mismatches = Vec::new();
    let mut tally = BTreeMap::new();
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let (program, target, want) = (program(row), target(row), expected(row));
        let entry = index(i128::from(row.nat("entry")));
        let arguments = integers(row.ctor("arguments"), &row.id);
        let kind = match want {
            Decision::Refused => "refused",
            Decision::BadArguments => "arguments",
            Decision::Unit | Decision::Value(_) => "returned",
            Decision::Fault(error) => error.variant(),
        };
        *tally.entry(kind).or_insert(0) += 1;

        let run = sc::check_for_target(program.clone(), target.as_ref())
            .map(|checked| checked.invoke(entry, &arguments));
        let same = match &run {
            Err(_) => want == Decision::Refused,
            Ok(run) => agrees(run, want),
        };
        let twin = sc::check_for_target(throwing(&program), target.as_ref())
            .map(|checked| checked.invoke(entry, &arguments));
        let twin_same = match (&twin, want) {
            (Err(_), want) => want == Decision::Refused,
            (Ok(Ok(Outcome::Raised(error))), want) => want == Decision::Fault(*error),
            (Ok(_), Decision::Fault(_)) => false,
            (Ok(run), want) => agrees(run, want),
        };
        if !same || !twin_same {
            mismatches.push(format!(
                "{}: Lean {want:?}, run {run:?}, throwing twin {twin:?}\n{program:?}",
                row.id
            ));
        }
    }
    report(&mismatches, tally.values().sum());
    assert_eq!(
        tally,
        BTreeMap::from([
            ("DivisionByZero", 31),
            ("OutOfRange", 67),
            ("Overflow", 68),
            ("arguments", 3),
            ("refused", 439),
            ("returned", 190),
        ])
    );
}

#[test]
fn rendered_source_matches_the_lean_decision() {
    let file = vectors();
    let mut mismatches = Vec::new();
    let mut codes = BTreeSet::new();
    let (mut rows, mut lowered_rows, mut compiled, mut closed) = (0, 0, 0, 0);
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let (program, target, want) = (program(row), target(row), expected(row));
        if program.functions.is_empty() {
            continue;
        }
        rows += 1;
        let entry = &program.functions[index(i128::from(row.nat("entry")))];
        let runs = entry.parameters.is_empty() && matches!(entry.result, Type::I32 | Type::Unit);
        let source = render(&program, !runs);
        let mut fail =
            |what: String| mismatches.push(format!("{}: {what}, Lean {want:?}\n{source}", row.id));

        let parsed = parse_source_program(&source)
            .unwrap_or_else(|error| panic!("{}: {error:?}\n{source}", row.id));
        match source_scalar_calls::lower(&parsed) {
            Ok(lowered) if lowered.program == program => lowered_rows += 1,
            Ok(lowered) => fail(format!("lowered to {:?}", lowered.program)),
            // The reader itself refuses an unbound name and a `unit` local.
            Err(_) if want == Decision::Refused => {}
            Err(error) => fail(format!("the reader refused: {}", error.message)),
        }
        if !source_scalar_calls::has_scalar_calls(&parsed) {
            continue;
        }
        compiled += 1;
        closed += usize::from(runs);
        let options = CompileOptions {
            entry: runs.then(|| format!("f{}", row.nat("entry"))),
            ..CompileOptions::default()
        };
        let module = compile_files_for_target(
            &[SourceFile::new("fragment.qr", source.as_str())],
            &options,
            target.as_ref(),
        );
        // A closed entry that faults refuses the module; a library runs nothing.
        let accepted = match want {
            Decision::Refused => false,
            Decision::Fault(_) => !runs,
            _ => true,
        };
        match module {
            Err(errors) => {
                codes.extend(errors.iter().map(|error| error.code.to_string()));
                if accepted {
                    fail(format!("the compiler refused: {errors:?}"));
                }
            }
            Ok(module) => {
                let value = match module.reference_observation.map(|run| run.outcome) {
                    Some(ExecutionOutcome::Ok { value, .. }) => Some(i128::from(value)),
                    _ => None,
                };
                let result = match want {
                    _ if !runs => None,
                    Decision::Unit => Some(0),
                    Decision::Value(value) => Some(value),
                    _ => None,
                };
                if !accepted
                    || value != result
                    || module.execution_profile != SourceExecutionProfile::ScalarCallsV1
                {
                    fail(format!("the compiler accepted with {value:?}"));
                }
            }
        }
    }
    report(&mismatches, rows);
    // An unbound name or callee is `Q013`, every other refusal is the route's.
    assert_eq!(codes, ["Q013", "Q020"].map(str::to_owned).into());
    assert_eq!((rows, lowered_rows, compiled, closed), (797, 784, 796, 45));
}

fn call(f: usize) -> Expr {
    Expr::Call(f, Vec::new())
}

/// `QCore.ScalarCallsTyping.chain_bound`: a chain of 64 functions is accepted
/// and a chain of 65 is refused.
#[test]
fn the_longest_admitted_call_chain_is_the_lean_bound() {
    let chain = |n: usize| Program {
        functions: (0..n)
            .map(|i| {
                let e = if i + 1 == n {
                    Expr::Literal(7)
                } else {
                    call(i + 1)
                };
                plain(vec![], Type::I32, vec![], End::Return(Some(e)))
            })
            .collect(),
        records: Vec::new(),
    };
    let run = sc::check(chain(64)).unwrap().invoke(0, &[]);
    assert_eq!(run, Ok(Outcome::Value(Some(7))));
    let refusal = sc::check(chain(65)).unwrap_err();
    assert_eq!(refusal.message, "scalar call depth exceeded");
}

/// The two resource outcomes of `checked_program_is_sound`. The programs are
/// accepted; each function calls the next one twice. Lean does not decide them
/// (100000 steps), so only the names of the outcomes are compared, not the bounds.
#[test]
fn accepted_programs_can_reach_the_step_and_call_bounds() {
    let doubling = |last: Option<Expr>| {
        let result = if last.is_some() {
            Type::I32
        } else {
            Type::Unit
        };
        let mut functions = (1..18)
            .map(|next| {
                let discarded = vec![Statement::Evaluate(call(next))];
                plain(vec![], result, discarded, End::Return(Some(call(next))))
            })
            .collect::<Vec<_>>();
        functions.push(plain(vec![], result, vec![], End::Return(last)));
        let program = Program {
            functions,
            records: Vec::new(),
        };
        let refusal = sc::check(program).unwrap().invoke(0, &[]).unwrap_err();
        refusal.message
    };
    assert_eq!(
        doubling(Some(Expr::Literal(7))),
        "scalar execution step bound exceeded"
    );
    assert_eq!(doubling(None), "scalar call count bound exceeded");
}

/// Recursion is outside the fragment: Lean's `check` refuses a cycle
/// (`recursion_is_outside_the_fragment`), and the compiler admits one whose
/// closed run stays within its bounds.
#[test]
fn bounded_recursion_is_outside_the_fragment() {
    let program = Program {
        functions: vec![plain(vec![], Type::I32, vec![], End::Return(Some(call(0))))],
        records: Vec::new(),
    };
    let checked = sc::check(program).unwrap();
    assert_eq!(checked.recursive(), &BTreeSet::from([0]));
    let refusal = checked.observe_admitted(0).unwrap_err();
    assert_eq!(refusal.message, "scalar call depth exceeded");
}
