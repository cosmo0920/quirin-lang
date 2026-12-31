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
//! `scalar_calls_constructs.vectors.json` (second slice) adds typed errors, records
//! and field writes, decided in `QCore.Vectors.ScalarCallsConstructsVectors` and
//! compared the same way. Its programs raise by themselves, so they need no
//! throwing twin.
//!
//! `scalar_calls_admission.vectors.json` holds recursive programs. Its `runs_*`
//! tables are runs as above. Its other tables ask whether the module is published,
//! as a library or with an entry, which `QCore.ScalarCallsAdmission` decides:
//! `admit_library` and `observe_admitted` must give the same answer for the same
//! reason, and the whole compiler must accept exactly the admitted modules.
//!
//! `scalar_calls_printing.vectors.json` (third slice) adds `print(EXPR);`, the line
//! statements, `flush;` and the `io` row. Its rows, decided by
//! `QCore.ScalarCallsPrinting.observe`, also compare every line of the run.
//!
//! `scalar_calls_floats.vectors.json` (fourth slice) adds `f32`, `f64` and the
//! `partial_eq`/`partial_ord` row, decided by
//! `QCore.ScalarCallsFloatPrograms.observeFloats`. A float is compared as a value: a
//! NaN is a NaN, whatever its payload. `dec` lines of a float are inside the Lean
//! fragment via `QCore.FloatRenderRoundtrip.decText` (`W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF`),
//! so every float `dec` row is decided and its rendered output compared byte for byte.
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
    self as sc, Arm, Block, End, Expr, Function, Line, Match, Op, Outcome, Pattern, Program, Raise,
    RecordDecl, Refusal, Statement, Type,
};
use qcore_core::scalar_floats;
use qcore_core::scalar_types::{
    ArithmeticError, Cmp, FloatEffect, PointerWidth, RecordedTarget, ScalarType,
};
use qcore_core::std_io::{Level, Rendering};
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

fn characters(codes: CtorValue<'_>, id: &str) -> String {
    integers(codes, id)
        .into_iter()
        .map(|code| char::from(u8::try_from(code).expect("a character code")))
        .collect()
}

fn option<'a>(value: CtorValue<'a>, id: &str) -> Option<CtorValue<'a>> {
    (value.ctor == "some").then(|| value.arg_ctor(0, id))
}

fn index(value: i128) -> usize {
    usize::try_from(value).expect("a natural index")
}

fn scalar(name: &str) -> ScalarType {
    ScalarType::parse_admitting_floats(name).unwrap_or_else(|| panic!("unknown scalar {name}"))
}

fn ty(value: CtorValue<'_>, id: &str) -> Type {
    match value.ctor {
        "unit" => Type::Unit,
        "scalar" => Type::Scalar(scalar(value.arg_str(0, id))),
        "record" => Type::Record(index(value.arg_int(0, id))),
        other => panic!("{id}: unknown type {other}"),
    }
}

/// The names in scope. Lean counts them, and the compiler's slots number the
/// bindings of the whole function, so a name of one arm keeps its slot from the
/// other. A name out of scope becomes a slot nothing binds.
#[derive(Clone, Default)]
struct Names {
    slots: Vec<usize>,
    errors: Vec<usize>,
    next_slot: usize,
    next_error: usize,
}
impl Names {
    fn slot(&self, level: usize) -> usize {
        self.slots.get(level).copied().unwrap_or(1000 + level)
    }
    fn error(&self, level: usize) -> usize {
        self.errors.get(level).copied().unwrap_or(1000 + level)
    }
    fn bind(&mut self) -> usize {
        self.slots.push(self.next_slot);
        self.next_slot += 1;
        self.next_slot - 1
    }
    fn bind_error(&mut self) -> usize {
        self.errors.push(self.next_error);
        self.next_error += 1;
        self.next_error - 1
    }
}

fn field_name(name: i128) -> String {
    format!("g{name}")
}

fn path(value: CtorValue<'_>, id: &str) -> Vec<String> {
    integers(value, id).into_iter().map(field_name).collect()
}

fn call_of(value: CtorValue<'_>, id: &str, names: &Names) -> Expr {
    let args = elements(value.arg_ctor(1, id), id);
    Expr::Call(
        index(value.arg_int(0, id)),
        args.into_iter().map(|arg| expr(arg, id, names)).collect(),
    )
}

fn expr(value: CtorValue<'_>, id: &str, names: &Names) -> Expr {
    let sub = |i| Box::new(expr(value.arg_ctor(i, id), id, names));
    match value.ctor {
        "int" => Expr::Literal(value.arg_int(0, id)),
        "float" => Expr::Float(characters(value.arg_ctor(0, id), id)),
        "bool" => Expr::Bool(value.arg_bool(0, id)),
        "slot" => Expr::Local(names.slot(index(value.arg_int(0, id)))),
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
        "call" => call_of(value, id, names),
        "propagate" => Expr::Try(Box::new(call_of(value, id, names))),
        "construct" => {
            let mut fields = Vec::new();
            let mut list = value.arg_ctor(1, id);
            while list.ctor == "cons" {
                let field = expr(list.arg_ctor(1, id), id, names);
                fields.push((field_name(list.arg_int(0, id)), field));
                list = list.arg_ctor(2, id);
            }
            Expr::Construct(index(value.arg_int(0, id)), fields)
        }
        "field" => Expr::Field(sub(0), path(value.arg_ctor(1, id), id)),
        other => panic!("{id}: unknown expression {other}"),
    }
}

fn rendering(name: &str, id: &str) -> Rendering {
    match name {
        "dec" => Rendering::Dec,
        "hex" => Rendering::Hex,
        other => panic!("{id}: unknown rendering {other}"),
    }
}

fn line(value: CtorValue<'_>, id: &str) -> Line {
    match value.ctor {
        "print" => Line::Print(rendering(value.arg_str(0, id), id)),
        "log" => {
            let level = Level::parse(value.arg_str(0, id)).expect("a level");
            Line::Log(level, rendering(value.arg_str(1, id), id))
        }
        other => panic!("{id}: unknown line {other}"),
    }
}

fn statements(value: CtorValue<'_>, id: &str, names: &mut Names) -> Vec<Statement> {
    elements(value, id)
        .into_iter()
        .map(|s| match s.ctor {
            "bind" => {
                let e = expr(s.arg_ctor(1, id), id, names);
                names.bind();
                Statement::Let(option(s.arg_ctor(0, id), id).map(|t| ty(t, id)), e)
            }
            "discard" => Statement::Evaluate(expr(s.arg_ctor(0, id), id, names)),
            "write" => Statement::Write(
                names.slot(index(s.arg_int(0, id))),
                path(s.arg_ctor(1, id), id),
                expr(s.arg_ctor(2, id), id, names),
            ),
            "print" => Statement::Print(expr(s.arg_ctor(0, id), id, names)),
            "line" => Statement::Line(
                line(s.arg_ctor(0, id), id),
                expr(s.arg_ctor(1, id), id, names),
            ),
            "flush" => Statement::Flush,
            other => panic!("{id}: unknown statement {other}"),
        })
        .collect()
}

fn arithmetic_error(name: &str, id: &str) -> ArithmeticError {
    match name {
        "overflow" => ArithmeticError::Overflow,
        "divisionByZero" => ArithmeticError::DivisionByZero,
        "outOfRange" => ArithmeticError::OutOfRange,
        other => panic!("{id}: unknown error {other}"),
    }
}

fn block(value: CtorValue<'_>, id: &str, names: &mut Names) -> Block {
    let statements = statements(value.arg_ctor(0, id), id, names);
    let end = match value.ctor {
        "ret" => End::Return(option(value.arg_ctor(1, id), id).map(|e| expr(e, id, names))),
        "raise" => {
            let raise = value.arg_ctor(1, id);
            End::Raise(match raise.ctor {
                "variant" => Raise::Variant(arithmetic_error(raise.arg_str(0, id), id)),
                "bound" => Raise::Bound(names.error(index(raise.arg_int(0, id)))),
                other => panic!("{id}: unknown raise {other}"),
            })
        }
        "handle" => {
            let args = elements(value.arg_ctor(2, id), id);
            let call = Expr::Call(
                index(value.arg_int(1, id)),
                args.into_iter().map(|arg| expr(arg, id, names)).collect(),
            );
            let ok_first = value.arg_bool(3, id);
            let arms = [ok_first, !ok_first].map(|ok| {
                let (slots, errors) = (names.slots.clone(), names.errors.clone());
                let pattern = if ok {
                    Pattern::Ok(names.bind())
                } else {
                    Pattern::Err(names.bind_error())
                };
                let body = block(value.arg_ctor(if ok { 4 } else { 5 }, id), id, names);
                (names.slots, names.errors) = (slots, errors);
                Arm { pattern, body }
            });
            End::Match(Box::new(Match {
                call,
                arms: arms.into(),
            }))
        }
        other => panic!("{id}: unknown block {other}"),
    };
    Block { statements, end }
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

/// A function of the first slice's spelling (`fn`: no row, a body that returns)
/// or with its row and block (`mk`).
fn function(f: CtorValue<'_>, id: &str) -> Function {
    let mut names = Names::default();
    let types = |list, names: &mut Names| {
        let types = elements(list, id).into_iter().map(|t| ty(t, id));
        let types: Vec<Type> = types.collect();
        types.iter().for_each(|_| {
            names.bind();
        });
        types
    };
    if f.ctor == "fn" {
        let parameters = types(f.arg_ctor(0, id), &mut names);
        let body = statements(f.arg_ctor(2, id), id, &mut names);
        let returned = option(f.arg_ctor(3, id), id).map(|e| expr(e, id, &names));
        let result = ty(f.arg_ctor(1, id), id);
        return plain(parameters, result, body, End::Return(returned));
    }
    let row = f.arg_ctor(0, id);
    let listed = row.ctor == "listed";
    // The earlier slices' rows do not state `io` or the comparison effects.
    let lists = |i| listed && row.args.len() > i && row.arg_bool(i, id);
    let effects = [(3, FloatEffect::PartialEq), (4, FloatEffect::PartialOrd)];
    Function {
        declared_io: listed.then(|| lists(2)),
        throws: listed && row.arg_bool(0, id),
        float_effects: effects
            .into_iter()
            .filter_map(|(i, effect)| lists(i).then_some(effect))
            .collect(),
        declares_mut: listed && row.arg_bool(1, id),
        parameters: types(f.arg_ctor(1, id), &mut names),
        result: ty(f.arg_ctor(2, id), id),
        body: block(f.arg_ctor(3, id), id, &mut names),
    }
}

fn program(row: &VectorRow) -> Program {
    let id = row.id.as_str();
    let records = match row.input.get("records") {
        None => Vec::new(),
        Some(_) => elements(row.ctor("records"), id)
            .into_iter()
            .enumerate()
            .map(|(r, fields)| RecordDecl {
                name: format!("R{r}"),
                fields: elements(fields, id)
                    .into_iter()
                    .map(|f| (field_name(f.arg_int(0, id)), ty(f.arg_ctor(1, id), id)))
                    .collect(),
            })
            .collect(),
    };
    Program {
        functions: elements(row.ctor("program"), id)
            .into_iter()
            .map(|f| function(f, id))
            .collect(),
        records,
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
#[derive(Clone, Debug, PartialEq, Eq)]
enum Decision {
    Refused,
    /// Accepted here, and outside the Lean fragment: a `dec` line of a float.
    Outside,
    BadArguments,
    Unit,
    Value(i128),
    Record(Vec<i128>),
    /// An operation's error in a function that declares none.
    Fault(ArithmeticError),
    /// An error the entry's own row declares.
    Raised(ArithmeticError),
}

fn expected(row: &VectorRow) -> Decision {
    let value = row.expected_ctor();
    // A printing row expects an outcome and its output.
    let value = if value.ctor == "mk" {
        value.arg_ctor(0, &row.id)
    } else {
        value
    };
    match value.ctor {
        "refused" => Decision::Refused,
        "outside" => Decision::Outside,
        "badArguments" => Decision::BadArguments,
        "unit" => Decision::Unit,
        "value" => Decision::Value(value.arg_int(0, &row.id)),
        "record" => Decision::Record(integers(value.arg_ctor(0, &row.id), &row.id)),
        "fault" => Decision::Fault(arithmetic_error(value.arg_str(0, &row.id), &row.id)),
        "raised" => Decision::Raised(arithmetic_error(value.arg_str(0, &row.id), &row.id)),
        other => panic!("{}: undecided row {other}", row.id),
    }
}

/// What a run wrote: the numbers of `print(EXPR);`, and the lines of the line
/// statements, each with its stream. No module has both.
type Written = (Vec<i128>, Vec<String>);

/// The output Lean expects of a printing row, with the tag and the stream the
/// route gives a line.
fn expected_output(row: &VectorRow) -> Option<Written> {
    let value = row.expected_ctor();
    if value.ctor != "mk" {
        return None;
    }
    let id = row.id.as_str();
    let (mut numbers, mut lines) = (Vec::new(), Vec::new());
    for event in elements(value.arg_ctor(1, id), id) {
        if event.ctor == "number" {
            numbers.push(event.arg_int(0, id));
            continue;
        }
        assert_eq!(event.ctor, "text", "{id}");
        let body = characters(event.arg_ctor(1, id), id);
        let level = event.arg_ctor(0, id);
        lines.push(match level.ctor {
            "none" => format!("out: {body}"),
            _ => format!("err: [{}] {body}", level.arg_str(0, id).to_uppercase()),
        });
    }
    Some((numbers, lines))
}

/// Whether a run's refusal is the one `want` names. The text of a refused
/// operation does not say which of its two faults happened; the throwing twin
/// compares that.
fn refusal_names(refusal: &Refusal, want: &Decision) -> bool {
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
        _ => false,
    }
}

/// The value as Lean's `canonical` has it: any NaN is the quiet one.
fn canonical(ty: Type, value: i128) -> i128 {
    match ty {
        Type::Scalar(ty) => scalar_floats::canonical(ty, value),
        _ => value,
    }
}

/// The outcome of a run of a function whose result is `ty`, a NaN as a NaN.
fn compared(program: &Program, ty: Type, outcome: Outcome) -> Outcome {
    match outcome {
        Outcome::Value(value) => Outcome::Value(value.map(|value| canonical(ty, value))),
        Outcome::Record(leaves) => {
            let types = program.leaves(ty);
            assert_eq!(types.len(), leaves.len());
            let leaves = types.into_iter().zip(leaves);
            Outcome::Record(
                leaves
                    .map(|(ty, n)| scalar_floats::canonical(ty, n))
                    .collect(),
            )
        }
        raised => raised,
    }
}

fn agrees(run: &Result<Outcome, Refusal>, want: &Decision) -> bool {
    match run {
        Ok(Outcome::Value(None)) => *want == Decision::Unit,
        Ok(Outcome::Value(Some(value))) => *want == Decision::Value(*value),
        Ok(Outcome::Raised(error)) => *want == Decision::Raised(*error),
        Ok(Outcome::Record(leaves)) => *want == Decision::Record(leaves.clone()),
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
        Expr::Float(text) => text.clone(),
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
        Expr::Try(call) => format!("{}?", text(call)),
        Expr::Construct(r, fields) => {
            let fields = fields
                .iter()
                .map(|(name, e)| format!("{name}: {}", text(e)));
            format!("R{r} {{ {} }}", fields.collect::<Vec<_>>().join(", "))
        }
        Expr::Field(base, path) => {
            // A path read in two steps keeps its parentheses.
            let base = match base.as_ref() {
                inner @ Expr::Field(..) => format!("({})", text(inner)),
                other => text(other),
            };
            format!("{base}.{}", path.join("."))
        }
    }
}

fn type_text(ty: Type) -> String {
    match ty {
        Type::Record(r) => format!("R{r}"),
        other => other.to_string(),
    }
}

/// The source has a line statement's operand as an integer literal or a name only, and
/// no statement that starts with a sign or a float literal.
fn has_a_spelling(block: &Block) -> bool {
    let spelled = |s: &Statement| match s {
        Statement::Line(_, e) => matches!(e, Expr::Literal(_) | Expr::Local(_)),
        Statement::Evaluate(e) => !matches!(e, Expr::Neg(_) | Expr::Float(_)),
        Statement::Match(m) => m.arms.iter().all(|arm| has_a_spelling(&arm.body)),
        Statement::MatchError(m) => m.arms.iter().all(|arm| has_a_spelling(&arm.body)),
        _ => true,
    };
    block.statements.iter().all(spelled)
        && match &block.end {
            End::Match(m) => m.arms.iter().all(|arm| has_a_spelling(&arm.body)),
            End::MatchError(m) => m.arms.iter().all(|arm| has_a_spelling(&arm.body)),
            _ => true,
        }
}

fn prints(block: &Block) -> bool {
    let shows = |s: &Statement| match s {
        Statement::Print(_) | Statement::Line(..) | Statement::Flush => true,
        Statement::Match(m) => m.arms.iter().any(|arm| prints(&arm.body)),
        Statement::MatchError(m) => m.arms.iter().any(|arm| prints(&arm.body)),
        _ => false,
    };
    block.statements.iter().any(shows)
        || matches!(&block.end, End::Match(m) if m.arms.iter().any(|arm| prints(&arm.body)))
        || matches!(&block.end, End::MatchError(m) if m.arms.iter().any(|arm| prints(&arm.body)))
}

fn line_text(line: Line, e: &Expr) -> String {
    let name = |rendering| match rendering {
        Rendering::Dec => "dec",
        Rendering::Hex => "hex",
    };
    let operand = match e {
        Expr::Literal(n) => n.to_string(),
        other => text(other),
    };
    match line {
        Line::Print(r) => format!("print {} {operand}; ", name(r)),
        Line::Log(level, r) => format!("log {} {} {operand}; ", level.keyword(), name(r)),
    }
}

/// `{ … }`; a `let` binds the next slot, as the reader numbers them.
fn block_text(block: &Block, slot: &mut usize) -> String {
    let mut out = String::from("{ ");
    for statement in &block.statements {
        match statement {
            Statement::Let(annotation, e) => {
                let annotation =
                    annotation.map_or(String::new(), |ty| format!(": {}", type_text(ty)));
                out += &format!("let x{slot}{annotation} = {}; ", text(e));
                *slot += 1;
            }
            Statement::Evaluate(e) => out += &format!("{}; ", text(e)),
            Statement::Write(slot, path, e) => {
                out += &format!("x{slot}.{} = {}; ", path.join("."), text(e));
            }
            Statement::Print(e) => out += &format!("print({}); ", text(e)),
            Statement::Line(line, e) => out += &line_text(*line, e),
            Statement::Flush => out += "flush; ",
            Statement::Match(m) => {
                let arms = m.arms.iter().map(|arm| {
                    let pattern = match arm.pattern {
                        Pattern::Ok(bound) => {
                            *slot += 1;
                            format!("Result::Ok {{ value: x{bound} }}")
                        }
                        Pattern::Err(bound) => format!("Result::Err {{ error: e{bound} }}"),
                    };
                    format!("{pattern} => {} ", block_text(&arm.body, slot))
                });
                out += &format!("match {} {{ {}}} ", text(&m.call), arms.collect::<String>());
            }
            Statement::MatchError(m) => {
                let arms = m
                    .arms
                    .iter()
                    .map(|arm| format!("{} => {} ", arm.variant, block_text(&arm.body, slot)));
                out += &format!("match e{} {{ {}}} ", m.error, arms.collect::<String>());
            }
        }
    }
    out += &match &block.end {
        End::Continue => String::new(),
        End::Return(Some(e)) => format!("return {}; ", text(e)),
        End::Return(None) => "return; ".into(),
        End::Raise(Raise::Bound(error)) => format!("raise e{error}; "),
        End::Raise(Raise::Variant(error)) => format!("raise {error}; "),
        End::Match(m) => {
            let arms = m.arms.iter().map(|arm| {
                let pattern = match arm.pattern {
                    Pattern::Ok(bound) => {
                        *slot += 1;
                        format!("Result::Ok {{ value: x{bound} }}")
                    }
                    Pattern::Err(bound) => format!("Result::Err {{ error: e{bound} }}"),
                };
                format!("{pattern} => {} ", block_text(&arm.body, slot))
            });
            format!("match {} {{ {}}} ", text(&m.call), arms.collect::<String>())
        }
        End::MatchError(m) => {
            let arms = m
                .arms
                .iter()
                .map(|arm| format!("{} => {} ", arm.variant, block_text(&arm.body, slot)));
            format!("match e{} {{ {}}} ", m.error, arms.collect::<String>())
        }
    };
    out + "}"
}

/// The program as source text; slot `i` is `xi`, error `i` is `ei`, function `i`
/// is `fi` and record `i` is `Ri`.
fn render(program: &Program, library: bool) -> String {
    let mut out = String::from(if library { "module library;\n" } else { "" });
    if program.functions.iter().any(|f| prints(&f.body)) {
        out += "#import std.io;\n#import std.fmt;\n#import std.logger;\n";
    }
    let named = |list: Vec<(String, Type)>| {
        let list = list.into_iter();
        let list = list.map(|(name, ty)| format!("{name}: {}", type_text(ty)));
        list.collect::<Vec<_>>().join(", ")
    };
    for record in &program.records {
        let fields = named(record.fields.clone());
        out += &format!("type {} {{ {fields} }}\n", record.name);
    }
    for (id, function) in program.functions.iter().enumerate() {
        let slots = function.parameters.iter().enumerate();
        let parameters = named(slots.map(|(i, ty)| (format!("x{i}"), *ty)).collect());
        let mut effects = Vec::new();
        if function.throws {
            effects.push("throws<ArithmeticError>");
        }
        if function.declares_mut {
            effects.push("mut");
        }
        if function.declared_io == Some(true) {
            effects.push("io");
        }
        effects.extend(function.float_effects.iter().map(|effect| effect.name()));
        let row = match function.declared_io {
            None => String::new(),
            Some(_) => format!("effects {{ {} }} ", effects.join(", ")),
        };
        out += &format!(
            "fn f{id}({parameters}) -> {} {row}{}\n",
            type_text(function.result),
            block_text(&function.body, &mut function.parameters.len())
        );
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

fn construct_vectors() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/scalar_calls_constructs.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.ScalarCallsConstructs");
    file
}

fn printing_vectors() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/scalar_calls_printing.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.ScalarCallsPrinting");
    file
}

fn float_vectors() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/scalar_calls_floats.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.ScalarCallsFloatPrograms");
    file
}

fn float_runs() -> VectorFile {
    let mut file = float_vectors();
    file.tables.retain(|table| table.name != "admissions");
    file
}

fn report(mismatches: &[String], rows: usize) {
    assert!(
        mismatches.is_empty(),
        "{} of {rows} rows differ from the Lean decision; first:\n{}",
        mismatches.len(),
        mismatches.join("\n")
    );
}

type Tally = BTreeMap<&'static str, usize>;

/// Every row through the checker and the evaluator; `twin` adds the throwing twin.
fn compare_runs(file: &VectorFile, twin: bool) -> Tally {
    let mut mismatches = Vec::new();
    let mut tally = BTreeMap::new();
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let (program, target, want) = (program(row), target(row), expected(row));
        let entry = index(i128::from(row.nat("entry")));
        let arguments = integers(row.ctor("arguments"), &row.id);
        let kind = match want {
            Decision::Refused => "refused",
            Decision::Outside => "outside",
            Decision::BadArguments => "arguments",
            Decision::Unit | Decision::Value(_) | Decision::Record(_) => "returned",
            Decision::Fault(error) => error.variant(),
            Decision::Raised(_) => "raised",
        };
        *tally.entry(kind).or_insert(0) += 1;

        let result = program.functions.get(entry).map(|f| f.result);
        let run = sc::check_for_target(program.clone(), target.as_ref()).map(|checked| {
            let run = checked.invoke(entry, &arguments);
            run.map(|run| compared(&program, result.expect("an entry"), run))
        });
        let same = match &run {
            Err(_) => want == Decision::Refused,
            Ok(_) if want == Decision::Outside => true,
            Ok(run) => agrees(run, &want),
        };
        let twin = twin.then(|| {
            sc::check_for_target(throwing(&program), target.as_ref())
                .map(|checked| checked.invoke(entry, &arguments))
        });
        let twin_same = match (&twin, &want) {
            (None, _) => true,
            (Some(Err(_)), want) => *want == Decision::Refused,
            (Some(Ok(Ok(Outcome::Raised(error)))), want) => *want == Decision::Fault(*error),
            (Some(Ok(_)), Decision::Fault(_)) => false,
            (Some(Ok(run)), want) => agrees(run, want),
        };
        // A run that refuses has no output on either side.
        let inside = want != Decision::Outside;
        let output = expected_output(row).filter(|_| inside).map(|want| {
            let run = sc::check_for_target(program.clone(), target.as_ref())
                .and_then(|checked| checked.observe_values(entry, &arguments));
            let found = run.map_or_else(
                |_| Written::default(),
                |run| {
                    let lines = run.lines.iter();
                    let lines = lines.map(|l| format!("{}: {}", l.stream.label(), l.text));
                    let numbers = run.stdout.iter().map(|n| i128::from(*n));
                    (numbers.collect(), lines.collect())
                },
            );
            (found, want)
        });
        if let Some((found, want)) = output.filter(|(found, want)| found != want) {
            mismatches.push(format!(
                "{}: wrote {found:?}, Lean {want:?}\n{program:?}",
                row.id
            ));
        }
        if !same || !twin_same {
            mismatches.push(format!(
                "{}: Lean {want:?}, run {run:?}, throwing twin {twin:?}\n{program:?}",
                row.id
            ));
        }
    }
    report(&mismatches, tally.values().sum());
    tally
}

#[test]
fn checker_and_evaluator_match_the_lean_decision() {
    assert_eq!(
        compare_runs(&vectors(), true),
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
fn constructs_match_the_lean_decision() {
    assert_eq!(
        compare_runs(&construct_vectors(), false),
        BTreeMap::from([
            ("DivisionByZero", 8),
            ("OutOfRange", 6),
            ("Overflow", 14),
            ("arguments", 1),
            ("raised", 148),
            ("refused", 367),
            ("returned", 170)
        ])
    );
}

#[test]
fn printing_matches_the_lean_decision() {
    assert_eq!(
        compare_runs(&printing_vectors(), false),
        BTreeMap::from([
            ("DivisionByZero", 5),
            ("OutOfRange", 3),
            ("Overflow", 12),
            ("arguments", 1),
            ("raised", 50),
            ("refused", 169),
            ("returned", 316),
        ])
    );
}

/// A NaN is compared as a NaN: `the_nan_rows_need_the_canonical_value` says that these
/// rows need it.
#[test]
fn floats_match_the_lean_decision() {
    assert_eq!(
        compare_runs(&float_runs(), false),
        BTreeMap::from([
            ("DivisionByZero", 7),
            ("OutOfRange", 49),
            ("Overflow", 1),
            ("arguments", 2),
            ("raised", 40),
            ("refused", 193),
            ("returned", 768),
        ])
    );
}

/// Caught-mutation check for `W48-QR-FLOAT-RENDER-ROUNDTRIP-PROOF`: the previously
/// `outside` float `dec` rows are now decided by Lean (`QCore.FloatRenderRoundtrip.decText`),
/// agree with Rust byte-for-byte, and mutating any rendered `dec` line is caught.
#[test]
fn float_dec_rows_catch_rendered_text_mutation() {
    let file = float_runs();
    let dec_ids = [
        "dec_of_a_float",
        "dec_of_a_float_literal",
        "dec_of_a_float_in_a_callee",
        "edited_110",
        "edited_112",
    ];
    let mut checked = 0;
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        if !dec_ids.contains(&row.id.as_str()) {
            continue;
        }
        let (program, target, want) = (program(row), target(row), expected(row));
        assert_ne!(
            want,
            Decision::Outside,
            "{} must be decided, not outside",
            row.id
        );
        let entry = index(i128::from(row.nat("entry")));
        let arguments = integers(row.ctor("arguments"), &row.id);
        let (_, want_lines) = expected_output(row).expect("printing row output");
        assert!(
            !want_lines.is_empty(),
            "{} must emit at least one dec line",
            row.id
        );
        let observed = sc::check_for_target(program, target.as_ref())
            .expect("accepted")
            .observe_values(entry, &arguments)
            .expect("runs");
        let found_lines: Vec<String> = observed
            .lines
            .iter()
            .map(|l| format!("{}: {}", l.stream.label(), l.text))
            .collect();
        assert_eq!(found_lines, want_lines, "{}: Lean/Rust dec text", row.id);
        let mut mutated = found_lines.clone();
        mutated[0].push('0');
        assert_ne!(
            mutated, want_lines,
            "{}: mutated dec text must be caught",
            row.id
        );
        checked += 1;
    }
    assert_eq!(checked, dec_ids.len());
}

/// Without `canonical` some rows would differ from Lean only in a NaN's payload.
#[test]
fn the_nan_rows_need_the_canonical_value() {
    let mut needed = 0;
    let file = float_runs();
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let (program, target, want) = (program(row), target(row), expected(row));
        if !matches!(want, Decision::Value(_) | Decision::Record(_)) {
            continue;
        }
        let entry = index(i128::from(row.nat("entry")));
        let arguments = integers(row.ctor("arguments"), &row.id);
        let run = sc::check_for_target(program, target.as_ref()).unwrap();
        needed += usize::from(!agrees(&run.invoke(entry, &arguments), &want));
    }
    // How many depends on the NaN the host's operations make; a payload passed as an
    // argument and returned needs it everywhere.
    assert!(needed > 0);
}

/// The rows with a function, and how many of them the reader lowers to the same
/// program, the selector takes, and the compiler runs as a closed entry.
type SourceCounts = (usize, usize, usize, usize);

/// Every row as source text, through the reader and the whole compiler. Returns
/// the counts and the refusal codes.
fn compare_sources(file: &VectorFile) -> (SourceCounts, BTreeSet<String>) {
    let mut mismatches = Vec::new();
    let mut codes = BTreeSet::new();
    let (mut rows, mut lowered_rows, mut compiled, mut closed) = (0, 0, 0, 0);
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let (program, target, want) = (program(row), target(row), expected(row));
        let spelled = program.functions.iter().all(|f| has_a_spelling(&f.body));
        if program.functions.is_empty() || !spelled {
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
        // A module of one function with a record is `source.buffer.v1`'s.
        let elsewhere = !program.records.is_empty() && program.functions.len() == 1;
        if elsewhere || !source_scalar_calls::has_scalar_calls(&parsed) {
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
                // A closed entry publishes its lines, if there are any.
                if want == Decision::Outside {
                    continue;
                }
                if let Some((_, lines)) = expected_output(row) {
                    let want = (runs && !lines.is_empty()).then_some(lines);
                    if module.extern_observation != want {
                        fail(format!("published {:?}", module.extern_observation));
                    }
                }
                // A closed entry publishes its value, `unit` as 0, or its error's tag.
                let published = module.reference_observation.map(|run| run.outcome);
                let same = match (&published, &want) {
                    (None, _) => !runs,
                    (Some(ExecutionOutcome::Ok { value, .. }), Decision::Unit) => *value == 0,
                    (Some(ExecutionOutcome::Ok { value, .. }), Decision::Value(want)) => {
                        i128::from(*value) == *want
                    }
                    (Some(ExecutionOutcome::Error { tag, .. }), Decision::Raised(error)) => {
                        *tag == u32::from(error.tag())
                    }
                    _ => false,
                };
                if !accepted
                    || !same
                    || module.execution_profile != SourceExecutionProfile::ScalarCallsV1
                {
                    fail(format!("the compiler accepted with {published:?}"));
                }
            }
        }
    }
    report(&mismatches, rows);
    ((rows, lowered_rows, compiled, closed), codes)
}

#[test]
fn rendered_source_matches_the_lean_decision() {
    let (counts, codes) = compare_sources(&vectors());
    // An unbound name or callee is `Q013`, every other refusal is the route's.
    assert_eq!(codes, ["Q013", "Q020"].map(str::to_owned).into());
    assert_eq!(counts, (797, 784, 796, 45));
}

#[test]
fn rendered_constructs_match_the_lean_decision() {
    let (counts, codes) = compare_sources(&construct_vectors());
    assert_eq!(codes, ["Q013", "Q020"].map(str::to_owned).into());
    assert_eq!(counts, (714, 649, 643, 63));
}

/// The rows whose line statements have a literal or a name for an operand.
#[test]
fn rendered_printing_matches_the_lean_decision() {
    let (counts, codes) = compare_sources(&printing_vectors());
    assert_eq!(codes, ["Q013", "Q020"].map(str::to_owned).into());
    assert_eq!(counts, (543, 525, 495, 206));
}

#[test]
fn rendered_floats_match_the_lean_decision() {
    let (counts, codes) = compare_sources(&float_runs());
    assert_eq!(codes, ["Q013", "Q020"].map(str::to_owned).into());
    assert_eq!(counts, (1054, 1038, 1001, 12));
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

/// The core checker does not end a `match` arm's scope: a hand-built program
/// whose second arm reads the first arm's slot passes it and reads the 0 the frame
/// starts with. Lean's checker refuses the name, and so does the reader, so no
/// source program gets here.
#[test]
fn only_the_reader_scopes_an_arms_names() {
    let arm = |pattern, e| Arm {
        pattern,
        body: Block {
            statements: vec![],
            end: End::Return(Some(e)),
        },
    };
    let handled = End::Match(Box::new(Match {
        call: call(1),
        arms: vec![
            arm(Pattern::Ok(0), Expr::Local(0)),
            arm(Pattern::Err(0), Expr::Local(0)),
        ],
    }));
    let raise = End::Raise(Raise::Variant(ArithmeticError::Overflow));
    let mut raising = plain(vec![], Type::I32, vec![], raise);
    raising.throws = true;
    raising.declared_io = Some(false);
    let program = Program {
        functions: vec![plain(vec![], Type::I32, vec![], handled), raising],
        records: vec![],
    };
    let source = render(&program, false);
    let run = sc::check(program).unwrap().invoke(0, &[]);
    assert_eq!(run, Ok(Outcome::Value(Some(0))));
    let parsed = parse_source_program(&source).unwrap();
    assert!(source_scalar_calls::lower(&parsed).is_err(), "{source}");
}

/// `QCore.ScalarCallsConstructs.leaf_bound`: a record of 256 leaves is accepted
/// and one of 257 is refused.
#[test]
fn the_largest_admitted_record_is_the_lean_bound() {
    let wide = |extra: i128| {
        let u8 = Type::Scalar(ScalarType::U8);
        let outer = (0..8).map(|n| (field_name(n), Type::Record(1)));
        let more = (0..extra).map(|n| (field_name(n + 8), u8));
        let record = |r, fields| RecordDecl {
            name: format!("R{r}"),
            fields,
        };
        let one = End::Return(Some(Expr::Literal(1)));
        sc::check(Program {
            functions: vec![plain(vec![], Type::I32, vec![], one)],
            records: vec![
                record(0, outer.chain(more).collect()),
                record(1, (0..32).map(|n| (field_name(n), u8)).collect()),
            ],
        })
    };
    let run = wide(0).unwrap().invoke(0, &[]);
    assert_eq!(run, Ok(Outcome::Value(Some(1))));
    let refusal = wide(1).unwrap_err();
    assert_eq!(
        refusal.message,
        "record `R0` holds more than 256 fields once expanded"
    );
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

fn lowered(source: &str) -> sc::Checked {
    let parsed = parse_source_program(source).unwrap();
    sc::check(source_scalar_calls::lower(&parsed).unwrap().program).unwrap()
}

/// `recursion_reaches_the_nesting_bound` and `the_measure_rule_is_needed`: too deep
/// for a vector row, which Lean decides under its default recursion limit.
#[test]
fn recursion_reaches_the_nesting_bound_as_in_lean() {
    let depth = |source: &str, entry, arguments: &[i128]| {
        let refusal = lowered(source).invoke(entry, arguments).unwrap_err();
        assert_eq!(refusal.message, "scalar call depth exceeded", "{source}");
    };
    depth("fn f() -> i32 { return f(); }", 0, &[]);
    let mutual = "fn f() -> i32 { return g(); }\nfn g() -> i32 { return f(); }";
    depth(mutual, 1, &[]);

    let sum = |cap: &str| {
        let row = "effects { throws<ArithmeticError> }";
        format!(
            "fn sum(n: u8) -> u8 {row} {{ {cap} match less(n) {{
               Result::Ok {{ value: m }} => {{ let s = sum(n - 1)?; return n + s; }}
               Result::Err {{ error: e }} => {{ return 0; }} }} }}
             fn less(n: u8) -> u8 {row} {{ return n - 1; }}
             fn top(n: u8) -> u8 {row} {{ return n + 193; }}"
        )
    };
    depth(&sum(""), 0, &[200]);
    assert!(lowered(&sum("")).admit_library().is_err());
    let capped = lowered(&sum("top(n)?;"));
    assert_eq!(capped.admit_library(), Ok(()));
    let raised = Outcome::Raised(ArithmeticError::Overflow);
    assert_eq!(capped.invoke(0, &[200]), Ok(raised));
}

/// `QCore.ScalarCallsAdmission.a_cycle_counts_once`, at the route's bound: a chain
/// of 63 functions may end in a cycle of two, and one of 64 may not.
#[test]
fn a_cycle_counts_once_in_the_longest_chain() {
    let chain = |n: usize| {
        let to = |f| plain(vec![], Type::I32, vec![], End::Return(Some(call(f))));
        let mut functions = (1..=n).map(to).collect::<Vec<_>>();
        functions.extend([to(n + 1), to(n)]);
        sc::check(Program {
            functions,
            records: vec![],
        })
    };
    assert_eq!(chain(63).unwrap().recursive(), &BTreeSet::from([63, 64]));
    let refusal = chain(64).unwrap_err();
    assert_eq!(refusal.message, "scalar call depth exceeded");
}

fn admission_vectors() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/scalar_calls_admission.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.ScalarCallsAdmission");
    file
}

#[test]
fn recursive_runs_match_the_lean_decision() {
    let mut file = admission_vectors();
    file.tables.retain(|table| table.name.starts_with("runs"));
    let tally = compare_runs(&file, false);
    assert_eq!(tally, BTreeMap::from([("raised", 4), ("returned", 15)]));
}

/// Every module to publish: the core rule against Lean's, for the same reason, and
/// the whole compiler on the rendered source.
fn compare_admissions(file: &VectorFile) -> (BTreeMap<String, usize>, usize) {
    let mut mismatches = Vec::new();
    let mut tally = BTreeMap::new();
    let mut compiled = 0;
    for row in file.tables.iter().flat_map(|table| &table.vectors) {
        let (program, target) = (program(row), target(row));
        let want = row.expected_ctor().ctor;
        *tally.entry(want.to_owned()).or_insert(0) += 1;
        let entry = row.ctor("entry");
        let entry = (entry.ctor == "some").then(|| index(entry.arg_int(0, &row.id)));

        let decided = match (
            sc::check_for_target(program.clone(), target.as_ref()),
            entry,
        ) {
            (Err(_), _) => "refused",
            (Ok(checked), None) => match checked.admit_library() {
                Ok(()) => "admitted",
                Err(_) => "library",
            },
            (Ok(checked), Some(entry)) => match checked.observe_admitted(entry) {
                Ok(_) => "admitted",
                Err(e) if e.message.contains("the closed entry run never invokes it") => {
                    "unreached"
                }
                Err(_) => "run",
            },
        };
        let source = render(&program, entry.is_none());
        if decided != want {
            mismatches.push(format!("{}: {decided}, Lean {want}\n{source}", row.id));
        }

        let parsed = parse_source_program(&source).unwrap();
        match source_scalar_calls::lower(&parsed) {
            Ok(lowered) => assert_eq!(lowered.program, program, "{}\n{source}", row.id),
            Err(error) => assert_eq!(want, "refused", "{}: {error:?}\n{source}", row.id),
        }
        // A module of one function with a record is `source.buffer.v1`'s.
        let elsewhere = !program.records.is_empty() && program.functions.len() == 1;
        if elsewhere || !source_scalar_calls::has_scalar_calls(&parsed) {
            continue;
        }
        compiled += 1;
        let options = CompileOptions {
            entry: entry.map(|entry| format!("f{entry}")),
            ..CompileOptions::default()
        };
        let module = compile_files_for_target(
            &[SourceFile::new("fragment.qr", source.as_str())],
            &options,
            target.as_ref(),
        );
        if decided == want && module.is_ok() != (want == "admitted") {
            let errors = module.err();
            mismatches.push(format!(
                "{}: compiled {errors:?}, Lean {want}\n{source}",
                row.id
            ));
        }
    }
    report(&mismatches, tally.values().sum());
    (tally, compiled)
}

#[test]
fn admission_matches_the_lean_decision() {
    let mut file = admission_vectors();
    file.tables.retain(|table| !table.name.starts_with("runs"));
    let (tally, compiled) = compare_admissions(&file);
    let counts = [
        ("admitted", 63),
        ("library", 119),
        ("refused", 17),
        ("run", 12),
        ("unreached", 29),
    ];
    assert_eq!(tally, counts.map(|(kind, n)| (kind.to_owned(), n)).into());
    assert_eq!(compiled, 237);
}

/// A float parameter is no measure, and an integer one beside it is.
#[test]
fn admission_with_floats_matches_the_lean_decision() {
    let mut file = float_vectors();
    file.tables.retain(|table| table.name == "admissions");
    let (tally, compiled) = compare_admissions(&file);
    let counts = [("admitted", 4), ("library", 4)];
    assert_eq!(tally, counts.map(|(kind, n)| (kind.to_owned(), n)).into());
    assert_eq!(compiled, 8);
}
