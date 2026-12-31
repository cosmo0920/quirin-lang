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

//! Card CONF-19 (`CONF-R07-LITERAL-ROUTES`): requirement R07's inventory of
//! the signed literal routes added since V06, each at its extrema and one past.
//!
//! V06 inventoried four signed literal routes, all `i32` or `i128`: the source
//! return, the emitted constant, the checked-task scalar operand (route a3) and
//! the observation predicate. Since then the fixed-width cards
//! (`W48-QR-SCALAR-TYPES` and R2–R6) and `W48-QR-FLOATING-POINT` added literals
//! of `i8`, `i16`, `i64`, `isize` (and `i32` at new positions), `f32` and `f64`.
//! Each **site** below is one function that reads a signed literal at a context
//! type and decides whether it is a value of that type. A position not
//! exercised here reaches one of these sites (the inventory in
//! `docs/reports/conf-19-conf-r07-literal-routes/README.md` names which), or
//! reads only `i32` through a route V06 already inventoried.
//!
//! For every site, every signed type the site admits, and both recorded
//! pointer widths (32 and 64; the FFI site only at the host's, because that
//! route records the running compiler's layout), the test checks four literals: `MIN` and `MAX`
//! are admitted, `MIN - 1` and `MAX + 1` are refused, and each refusal's code
//! and message are pinned. A float has no integer neighbour, so its extrema
//! are the largest finite magnitude and the smallest subnormal magnitude, each
//! spelled two ways (shortest round-trip, and the 17-digit decimal just inside
//! the rounding tie), and its "one past" is the 17-digit decimal just outside
//! that tie: the first that rounds to infinity, or the largest that rounds to
//! zero. Both signs are checked. The test confirms each float boundary against
//! Rust's own IEEE parse before it uses it.
//!
//! Card `LITERAL-READER-THEOREM` adds the rows of
//! `literal_reader.vectors.json`: every integer site, at every signed and
//! unsigned type and both widths, decides each spelling as
//! `QCore.LiteralReader.readAt` does, and an admitted one reaches the emitted C
//! as the value Lean reads.
//!
//! Card `INTEGER-LITERAL-EXTREMA` removed the three exceptions that comparison
//! recorded: the extern arguments read at their parameter's type (X1, and X5 in an
//! error arm), and the two C forms that had no reading at their minimum. The
//! native runs of every emitter it touched are `integer_literal_extrema.rs`.
//!
//! No test here writes output of its own.
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget, ScalarType};
use qcore_compiler::{
    CompileOptions, CompiledModule, FileDiagnostic, SourceExecutionProfile, SourceFile,
    compile_files_for_target,
};

const SIGNED: [ScalarType; 5] = [
    ScalarType::I8,
    ScalarType::I16,
    ScalarType::I32,
    ScalarType::I64,
    ScalarType::Isize,
];
const UNSIGNED: [ScalarType; 5] = [
    ScalarType::U8,
    ScalarType::U16,
    ScalarType::U32,
    ScalarType::U64,
    ScalarType::Usize,
];
const FLOATS: [ScalarType; 2] = [ScalarType::F32, ScalarType::F64];
const WIDTHS: [PointerWidth; 2] = [PointerWidth::W32, PointerWidth::W64];

fn target(width: PointerWidth) -> RecordedTarget {
    RecordedTarget {
        pointer_width: width,
        triple: match width {
            PointerWidth::W32 => "i686-unknown-linux-gnu".into(),
            PointerWidth::W64 => "x86_64-unknown-linux-gnu".into(),
        },
        compiler: "the host C compiler".into(),
    }
}

// ------------------------------------------------------------- float bounds

/// One float literal at the boundary and what it must read as.
struct FloatBound {
    text: &'static str,
    /// `Some(bits)` when the literal is a value of the type, `None` when it is
    /// refused (it rounds to infinity, or it is nonzero and rounds to zero).
    reads_as: Option<u64>,
}

/// The boundary literals of `ty`, magnitudes only (each is also checked with a
/// leading `-`).
fn float_bounds(ty: ScalarType) -> Vec<FloatBound> {
    match ty {
        ScalarType::F32 => vec![
            // f32::MAX, shortest spelling.
            FloatBound {
                text: "3.4028235e38",
                reads_as: Some(u64::from(f32::MAX.to_bits())),
            },
            // Just below the tie (2^128 - 2^103), which rounds to infinity.
            FloatBound {
                text: "3.4028235677973366e38",
                reads_as: Some(u64::from(f32::MAX.to_bits())),
            },
            FloatBound {
                text: "3.4028235677973367e38",
                reads_as: None,
            },
            // The smallest subnormal, 2^-149, shortest spelling.
            FloatBound {
                text: "1e-45",
                reads_as: Some(1),
            },
            // Just above the tie 2^-150, which rounds to zero.
            FloatBound {
                text: "7.0064923216240854e-46",
                reads_as: Some(1),
            },
            FloatBound {
                text: "7.0064923216240853e-46",
                reads_as: None,
            },
        ],
        ScalarType::F64 => vec![
            FloatBound {
                text: "1.7976931348623157e308",
                reads_as: Some(f64::MAX.to_bits()),
            },
            // Just below the tie (2^1024 - 2^970).
            FloatBound {
                text: "1.7976931348623158e308",
                reads_as: Some(f64::MAX.to_bits()),
            },
            FloatBound {
                text: "1.7976931348623159e308",
                reads_as: None,
            },
            FloatBound {
                text: "5e-324",
                reads_as: Some(1),
            },
            // Just above the tie 2^-1075.
            FloatBound {
                text: "2.4703282292062328e-324",
                reads_as: Some(1),
            },
            FloatBound {
                text: "2.4703282292062327e-324",
                reads_as: None,
            },
        ],
        other => unreachable!("{other} is not a float"),
    }
}

/// The boundary literals are what this file says they are under the host's
/// own IEEE parse, independently of the compiler's literal reader.
#[test]
fn the_float_boundaries_are_the_ieee_extrema_and_their_neighbours() {
    for ty in FLOATS {
        for bound in float_bounds(ty) {
            let (bits, infinite, zero) = match ty {
                ScalarType::F32 => {
                    let v: f32 = bound.text.parse().unwrap();
                    (u64::from(v.to_bits()), v.is_infinite(), v == 0.0)
                }
                _ => {
                    let v: f64 = bound.text.parse().unwrap();
                    (v.to_bits(), v.is_infinite(), v == 0.0)
                }
            };
            match bound.reads_as {
                Some(expected) => assert_eq!(bits, expected, "{ty} {}", bound.text),
                None => assert!(infinite || zero, "{ty} {} is a value", bound.text),
            }
        }
    }
}

// ------------------------------------------------------------------ sites

/// How a site's program is compiled.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Options {
    Plain,
    Extern,
    /// `source.ffi.v1` against the card's own small C library, whose layout
    /// the running compiler records: checked at the host's width only.
    Ffi,
}

/// One literal site and a representative position reaching it.
struct Site {
    id: &'static str,
    /// The profile an admitted program is checked on.
    profile: SourceExecutionProfile,
    /// The integer and float types the site reads literals at.
    integers: &'static [ScalarType],
    floats: &'static [ScalarType],
    options: Options,
    /// The program with `LIT` at a position of type `ty`.
    program: fn(ScalarType, &str) -> String,
    /// The pinned refusal of an out-of-range literal: (code, message fragment).
    refusal: fn(ScalarType, &str, Refused) -> (&'static str, String),
}

/// Why a literal is out of range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refused {
    Below,
    Above,
    Infinite,
    Zero,
}

const IO: &str = "#import std.fmt;\n#import std.io;\n#import std.logger;\n";
const EXTERN: &str = "#import std.extern;\n#import std.fmt;\n#import std.io;\n#import std.logger;\nerror Failure { Failed; }\n";
const TASKS: &str = "#import std.concurrency;\n#import std.fmt;\n#import std.io;\n#import std.logger;\nconcurrency checked;\n";
const TASK_ROW: &str = "throws<SpawnError>, spawn, join, may_block";
const PAYLOADS: &str = "#import std.concurrency;\nconcurrency checked;\n";
const PAYLOAD_ROW: &str = "alloc, throws<AllocError>, spawn, join, may_block";
const BUFFER: &str =
    "#import std.buffer;\n#import std.fmt;\n#import std.io;\n#import std.logger;\n";

fn zero(ty: ScalarType) -> &'static str {
    if ty.is_float() { "0.0" } else { "0" }
}

/// Per type: `q_seq_T()` returns a `T`, `q_expect_T(value: T)` takes one;
/// data only, never custody.
fn extern_contracts() -> String {
    let mut text = String::from(
        "module contract;\n\nextern fn q_open(size: i32) -> ptr<mut, u8>\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(size);\n    ensures normal resource_return_owned(nullable);\n};\n\n",
    );
    for ty in SIGNED
        .iter()
        .chain(&UNSIGNED)
        .chain(&FLOATS)
        .chain(&[ScalarType::Bool])
    {
        text.push_str(&format!(
            "extern fn q_seq_{ty}() -> {ty}\ncontract {{\n    requires resource_contract_v1;\n    ensures normal resource_return_none();\n}};\n\nextern fn q_expect_{ty}(value: {ty}) -> unit\ncontract {{\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(value);\n    ensures normal resource_return_none();\n}};\n\nextern fn q_close_{ty}(buffer: ptr<mut, u8>, value: {ty}) -> unit\ncontract {{\n    requires resource_contract_v1;\n    ensures normal resource_consumed(buffer, nonnull);\n    ensures normal resource_borrowed(value);\n    ensures normal resource_return_none();\n}};\n\n"
        ));
    }
    text
}

fn extern_program(ty: ScalarType, body: &str) -> String {
    format!(
        "{EXTERN}extern fn q_seq_{ty}() -> {ty};\nextern fn q_expect_{ty}(value: {ty}) -> unit;\nfn main() -> unit effects {{ io }} {{\n{body}    flush;\n    return;\n}}\n"
    )
}

/// An error arm that releases `a` through a call taking `LIT` (its second
/// argument), and the same release on the success path taking zero.
fn error_arm_program(ty: ScalarType, lit: &str) -> String {
    format!(
        "#import std.extern;\nerror Failure {{ Failed; }}\nextern fn q_open(size: i32) -> ptr<mut, u8>;\nextern fn q_close_{ty}(buffer: ptr<mut, u8>, value: {ty}) -> unit;\nfn main() -> unit effects {{ io, alloc, mut }} {{\n    let a = q_open(1) succeeds true else raise Failure;\n    let b = q_open(2) succeeds false else q_close_{ty}(move a, {lit}) raise Failure;\n    q_close_{ty}(move b, 0);\n    q_close_{ty}(move a, 0);\n    return;\n}}\n"
    )
}

fn value_refusal(
    code: &'static str,
) -> impl Fn(ScalarType, &str, Refused) -> (&'static str, String) {
    move |ty, lit, why| match why {
        Refused::Below | Refused::Above => (code, format!("`{lit}` is not a value of `{ty}`")),
        Refused::Infinite => (
            code,
            format!("this `{ty}` literal rounds to infinity: it is outside the type"),
        ),
        Refused::Zero => (
            code,
            format!("this `{ty}` literal is nonzero and rounds to zero at the type"),
        ),
    }
}

/// The task route: an `i32` literal is route (a3)'s scalar operand, refused at
/// C emission as V06 recorded; every other type is the fixed-width reader's.
fn task_refusal(ty: ScalarType, lit: &str, why: Refused) -> (&'static str, String) {
    match ty {
        ScalarType::I32 => ("Q500", "integer literal is outside i32".to_owned()),
        _ => value_refusal("Q020")(ty, lit, why),
    }
}

const STRING: &str = "#import std.string;\n#import std.buffer;\n#import std.fmt;\n#import std.io;\n#import std.logger;\n";

/// Card `W48-QR-SCALAR-TYPES-R6`'s composed epoch (`scalar_epoch_tasks.rs`),
/// with `LIT` as the creator's first typed value.
fn epoch_program(ty: ScalarType, lit: &str) -> String {
    let one = if ty.is_float() { "1.0" } else { "1" };
    format!(
        "#import std.concurrency;
concurrency checked;
fn scale(x: {ty}, y: {ty}) -> {ty} effects {{ throws<ArithmeticError> }} {{
    let z = x * y;
    return z;
}}
fn keep(buffer: own<Buffer<u16>> use one) -> own<Buffer<u16>> {{
    let seen = qcore_buffer_read(buffer);
    return move buffer;
}}
fn main() -> i32 effects {{ alloc, throws<AllocError>, throws<SpawnError>, throws<ArithmeticError>, spawn, join, may_block }} {{
    thread scope plan epoch {{
        bound 65536 effort 1000;
        overhead scope 512 thread 128;
        thread scope scale {{
            copy;
            copy;
            peak 256;
            effort 4;
            credit 512 effort 20;
        }}
        thread scope keep {{
            move;
            peak 1024;
            effort 10;
            credit 4096 effort 100;
            retained 64;
            join(drop);
        }}
    }}
    let a: {ty} = {lit};
    let b: {ty} = {one};
    let seed: u16 = 65535;
    let folded = seed - 1;
    let buffer = qcore_buffer_new(folded)?;
    thread scope s {{
        match spawn s scale(copy a, copy b) {{
            Result::Ok {{ value: first }} => {{
                match spawn s keep(move buffer) {{
                    Result::Ok {{ value: second }} => {{
                        let returned = join move second?;
                        let back = qcore_buffer_read(returned);
                        drop returned;
                        let product = join move first?;
                        return 0;
                    }}
                    Result::Err {{ error: failure }} => {{
                        drop buffer;
                        let product = join move first?;
                        raise failure;
                    }}
                }}
            }}
            Result::Err {{ error: failure }} => {{
                drop buffer;
                raise failure;
            }}
        }}
    }}
}}
"
    )
}

const ALL_SIGNED: &[ScalarType] = &SIGNED;
const ALL_FLOATS: &[ScalarType] = &FLOATS;
const F64_ONLY: &[ScalarType] = &[ScalarType::F64];
const NONE: &[ScalarType] = &[];

fn sites() -> Vec<Site> {
    vec![
        // `scalar_calls::Checker::elab`, `Expr::Literal` / `Expr::Float`.
        Site {
            id: "S1 source.scalar-calls.v1 typed let",
            profile: SourceExecutionProfile::ScalarCallsV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Plain,
            program: |ty, lit| {
                format!("{IO}fn main() -> unit {{ let a: {ty} = {lit}; print dec a; return; }}\n")
            },
            refusal: |ty, lit, why| match why {
                Refused::Below | Refused::Above => {
                    ("Q020", format!("integer literal outside {ty}"))
                }
                Refused::Infinite => (
                    "Q020",
                    format!(
                        "the float literal `{}` is outside {ty}: it rounds to infinity",
                        lit.trim_start_matches('-')
                    ),
                ),
                Refused::Zero => (
                    "Q020",
                    format!(
                        "the float literal `{}` is nonzero and rounds to zero at {ty}",
                        lit.trim_start_matches('-')
                    ),
                ),
            },
        },
        // `source_extern` argument reader, then `extern_call`'s argument check.
        Site {
            id: "X1 source.extern-call.v1 argument at a declared parameter",
            profile: SourceExecutionProfile::ComposedStdIoExternV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Extern,
            program: |ty, lit| extern_program(ty, &format!("    q_expect_{ty}({lit});\n")),
            refusal: |ty, lit, why| match why {
                Refused::Below | Refused::Above => {
                    ("Q024", format!("`{lit}` is not a value of `{ty}`"))
                }
                Refused::Infinite => (
                    "Q024",
                    format!(
                        "the `{ty}` literal `{}` rounds to infinity: it is outside the type",
                        lit.trim_start_matches('-')
                    ),
                ),
                Refused::Zero => (
                    "Q024",
                    format!(
                        "the `{ty}` literal `{}` is nonzero and rounds to zero at the type",
                        lit.trim_start_matches('-')
                    ),
                ),
            },
        },
        // `source_extern` outcome reader, then `extern_call`'s outcome check.
        Site {
            id: "X2 source.extern-call.v1 declared outcome",
            profile: SourceExecutionProfile::ComposedStdIoExternV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Extern,
            program: |ty, lit| {
                extern_program(
                    ty,
                    &format!("    let a = q_seq_{ty}() succeeds {lit};\n    print dec a;\n"),
                )
            },
            refusal: |ty, lit, why| match why {
                Refused::Below | Refused::Above => (
                    "Q024",
                    format!(
                        "`q_seq_{ty}` declares a `{ty}` result and `succeeds {lit}` is not a value of `{ty}`"
                    ),
                ),
                Refused::Infinite => (
                    "Q024",
                    format!(
                        "`q_seq_{ty}` declares a `{ty}` result and its outcome literal rounds to infinity: it is outside the type"
                    ),
                ),
                Refused::Zero => (
                    "Q024",
                    format!(
                        "`q_seq_{ty}` declares a `{ty}` result and its outcome literal is nonzero and rounds to zero at the type"
                    ),
                ),
            },
        },
        // `scalar_values::Decider::operand` on the extern route.
        Site {
            id: "X3 source.extern-call.v1 value-statement operand",
            profile: SourceExecutionProfile::ComposedStdIoExternV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Extern,
            program: |ty, lit| {
                extern_program(
                    ty,
                    &format!(
                        "    let a = q_seq_{ty}() succeeds {};\n    let z = a + {lit};\n    print dec z;\n",
                        zero(ty)
                    ),
                )
            },
            refusal: |ty, lit, why| value_refusal("Q024")(ty, lit, why),
        },
        // `source_extern`'s float binding `let x = FLOAT;` (an `f64`).
        Site {
            id: "X4 source.extern-call.v1 float binding",
            profile: SourceExecutionProfile::ComposedStdIoExternV1,
            integers: NONE,
            floats: F64_ONLY,
            options: Options::Extern,
            program: |ty, lit| {
                // A declared call keeps the module on the extern route; the binding
                // is read through a value statement (CONF-19 finding: rendering a
                // float binding directly is refused at Q043).
                extern_program(
                    ty,
                    &format!(
                        "    let a = q_seq_{ty}() succeeds 0.0;\n    let x = {lit};\n    let z = a + x;\n    print dec z;\n"
                    ),
                )
            },
            refusal: |ty, lit, why| value_refusal("Q024")(ty, lit, why),
        },
        // The same reader and check in an error arm's disposition, which takes
        // no float literal (card `INTEGER-LITERAL-EXTREMA`).
        Site {
            id: "X5 source.extern-call.v1 error-arm argument",
            profile: SourceExecutionProfile::ExternCallsV1,
            integers: ALL_SIGNED,
            floats: NONE,
            options: Options::Extern,
            program: error_arm_program,
            refusal: |ty, lit, why| value_refusal("Q024")(ty, lit, why),
        },
        // `source_tasks::fixed_literal`: a typed `let` in a worker. An `i32`
        // literal is route (a3)'s scalar operand, as before.
        Site {
            id: "T1 source.tasks typed let in a worker",
            profile: SourceExecutionProfile::ComposedStdIoTasksV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Plain,
            program: |ty, lit| {
                format!(
                    "{TASKS}fn worker(x: {ty}) -> {ty} {{ let y: {ty} = {lit}; return y; }}\nfn main() -> i32 effects {{ {TASK_ROW}, io }} {{\n    let v: {ty} = {};\n    thread scope s {{\n        let h = spawn s worker(copy v)?;\n        let r = join move h?;\n        print dec r;\n        return 0;\n    }}\n}}\n",
                    zero(ty)
                )
            },
            refusal: task_refusal,
        },
        // `scalar_values::Decider::operand` on the task route.
        Site {
            id: "T2 source.tasks value-statement operand",
            profile: SourceExecutionProfile::ComposedStdIoTasksV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Plain,
            program: |ty, lit| {
                format!(
                    "{TASKS}fn worker(x: {ty}) -> {ty} {{ return x; }}\nfn main() -> i32 effects {{ {TASK_ROW}, io }} {{\n    let v: {ty} = {};\n    let z = v + {lit};\n    thread scope s {{\n        let h = spawn s worker(copy z)?;\n        let r = join move h?;\n        print dec r;\n        return 0;\n    }}\n}}\n",
                    zero(ty)
                )
            },
            refusal: |ty, lit, why| value_refusal("Q020")(ty, lit, why),
        },
        // `source_tasks::fixed_literal` again, through a second position: the
        // typed `Buffer<T>` payload write (also `qcore_stack_local(LIT)` and a
        // worker's `return LIT;`). An `i32` payload keeps route (a3)'s reader.
        Site {
            id: "T3 source.tasks Buffer<T> payload write",
            profile: SourceExecutionProfile::ScopedReadSharesV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Plain,
            program: |ty, lit| {
                format!(
                    "{PAYLOADS}fn main() -> i32 effects {{ {PAYLOAD_ROW} }} {{\n    let v: {ty} = {};\n    let b = qcore_buffer_new(v)?;\n    let w = qcore_buffer_write(b, {lit});\n    drop b;\n    return 0;\n}}\n",
                    zero(ty)
                )
            },
            refusal: task_refusal,
        },
        // `std_buffer`'s record-field literal check.
        Site {
            id: "B1 source.buffer.v1 record field",
            profile: SourceExecutionProfile::StandardBufferV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Plain,
            program: |ty, lit| {
                format!(
                    "{IO}type R {{ f: {ty} }}\nfn main() -> unit effects {{ io }} {{\n    let r = R {{ f: {lit} }};\n    let v = r.f;\n    print dec v;\n    return;\n}}\n"
                )
            },
            // An `i32` field is read by the route's own `i32` reader, as
            // before the fixed-width cards: out of range is its shape refusal.
            refusal: |ty, lit, why| match ty {
                ScalarType::I32 => (
                    "Q051",
                    "`R.f` is supplied a value that is not one `source.buffer.v1` decides"
                        .to_owned(),
                ),
                _ => value_refusal("Q053")(ty, lit, why),
            },
        },
        // `scalar_values::Decider::operand` on the buffer route.
        Site {
            id: "B2 source.buffer.v1 value-statement operand",
            profile: SourceExecutionProfile::StandardBufferV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Plain,
            program: |ty, lit| {
                format!(
                    "{BUFFER}type R {{ a: {ty} }}\nfn main() -> unit effects {{ io, alloc, mut }} {{\n    let buf = bytes(4);\n    let r = R {{ a: {} }};\n    let x = r.a;\n    let z = x + {lit};\n    print dec z;\n    drop buf;\n    return;\n}}\n",
                    zero(ty)
                )
            },
            refusal: |ty, lit, why| value_refusal("Q053")(ty, lit, why),
        },
        // `source_std_buffer`'s float binding `let x = FLOAT;` (an `f64`).
        Site {
            id: "B3 source.buffer.v1 float binding",
            profile: SourceExecutionProfile::StandardBufferV1,
            integers: NONE,
            floats: F64_ONLY,
            options: Options::Plain,
            program: |_, lit| {
                format!(
                    "{BUFFER}fn main() -> unit effects {{ io, alloc, mut }} {{\n    let buf = bytes(4);\n    let x = {lit};\n    print dec x;\n    drop buf;\n    return;\n}}\n"
                )
            },
            refusal: |ty, lit, why| value_refusal("Q053")(ty, lit, why),
        },
        // `scalar_values::Decider::operand` again, on the composed string
        // route (`source.string.v1` holding a buffer), which `source.buffer.v1`'s
        // reader and runner decide (card `W48-QR-SCALAR-TYPES-R6`, item 4).
        Site {
            id: "C1 source.string.v1 (composed) value-statement operand",
            profile: SourceExecutionProfile::StandardStringV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Plain,
            program: |ty, lit| {
                format!(
                    "{STRING}fn main() -> unit effects {{ io, alloc, mut }} {{\n    let b = bytes(4);\n    for p in 0..4 {{\n        b[p] = 97;\n    }}\n    let all = borrow_utf8(b);\n    print all;\n    let n = {} as {ty};\n    let z = n + {lit};\n    print dec z;\n    drop b;\n    return;\n}}\n",
                    zero(ty)
                )
            },
            refusal: |ty, lit, why| value_refusal("Q077")(ty, lit, why),
        },
        // `source_tasks::fixed_literal` again, on the composed epoch route
        // (`source.epoch.tasks.v1`), whose task half the task route checks
        // (card `W48-QR-SCALAR-TYPES-R6`, item 2): the creator's typed `let`.
        Site {
            id: "E1 source.epoch.tasks.v1 creator typed let",
            profile: SourceExecutionProfile::ComposedEpochTasksV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Plain,
            program: |ty, lit| epoch_program(ty, lit),
            refusal: task_refusal,
        },
        // `ffi::literal_at`: struct! field values, `#c_ffi` arguments and
        // declared outcomes.
        Site {
            id: "F1 source.ffi.v1 struct! field",
            profile: SourceExecutionProfile::FfiV1,
            integers: ALL_SIGNED,
            floats: ALL_FLOATS,
            options: Options::Ffi,
            program: |ty, lit| {
                let fields = FFI_FIELDS
                    .iter()
                    .map(|(name, field)| {
                        let value = if *field == ty { lit } else { zero(*field) };
                        format!("{name}: {value}")
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let read = ffi_field(ty);
                format!(
                    "{FFI_HEAD}fn main() -> unit effects {{ io }} {{\n    let p = Fields {{ {fields} }};\n    let v = p.{read};\n    print dec v;\n    let t = r07_touch(1);\n    return;\n}}\n"
                )
            },
            refusal: |ty, lit, why| match why {
                Refused::Below | Refused::Above => (
                    "Q053",
                    format!(
                        "`{lit}` is not a `{ty}` value, which field `{}` takes",
                        ffi_field(ty)
                    ),
                ),
                // The message shows the literal as its `f64` reading.
                Refused::Infinite | Refused::Zero => (
                    "Q053",
                    format!(
                        "is not a `{ty}` value, which field `{}` takes",
                        ffi_field(ty)
                    ),
                ),
            },
        },
    ]
}

const FFI_FIELDS: [(&str, ScalarType); 12] = [
    ("a", ScalarType::I8),
    ("b", ScalarType::I16),
    ("c", ScalarType::I32),
    ("d", ScalarType::I64),
    ("e", ScalarType::Isize),
    ("f", ScalarType::F32),
    ("g", ScalarType::F64),
    ("h", ScalarType::U8),
    ("i", ScalarType::U16),
    ("j", ScalarType::U32),
    ("k", ScalarType::U64),
    ("l", ScalarType::Usize),
];

fn ffi_field(ty: ScalarType) -> &'static str {
    FFI_FIELDS
        .iter()
        .find(|(_, field)| *field == ty)
        .map(|(name, _)| *name)
        .expect("a listed type")
}

const FFI_HEADER: &str = "#ifndef R07_H\n#define R07_H\n#include <stddef.h>\n#include <stdint.h>\nstruct r07_fields {\n    int8_t a;\n    int16_t b;\n    int32_t c;\n    int64_t d;\n    ptrdiff_t e;\n    float f;\n    double g;\n    uint8_t h;\n    uint16_t i;\n    uint32_t j;\n    uint64_t k;\n    size_t l;\n};\nint32_t r07_touch(int32_t v);\n#endif\n";
const FFI_LIBRARY: &str = "#include \"r07.h\"\nint32_t r07_touch(int32_t v) { return v; }\n";
const FFI_CONTRACTS: &str = "module contract;\n\n[| quant #c_ffi |]\nextern fn r07_touch(v: i32) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(v);\n    ensures normal resource_return_none();\n};\n";
const FFI_HEAD: &str = "#import std.ffi.unsafe;\n#import std.extern;\n#import std.fmt;\n#import std.io;\n#import std.logger;\nextern library r07;\nstruct! { type Fields = c\"struct r07_fields\" from \"r07.h\"; fields { a: i8, b: i16, c: i32, d: i64, e: isize, f: f32, g: f64, h: u8, i: u16, j: u32, k: u64, l: usize } }\nextern fn r07_touch(v: i32) -> i32;\n";

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;
#[path = "../../tests/support/qrlib.rs"]
mod qrlib;

use decision_vectors::{VectorFile, VectorRow};

fn ffi_contracts() -> BTreeMap<String, String> {
    BTreeMap::from([("r07.qv".to_owned(), FFI_CONTRACTS.to_owned())])
}

/// The host's recorded target, as the FFI route requires (the running
/// compiler and its triple).
fn ffi_target() -> RecordedTarget {
    let (compiler, triple) = qcore_c_gateway::ffi_layout::running_compiler()
        .expect("Clang is required for the FFI route");
    RecordedTarget {
        pointer_width: if cfg!(target_pointer_width = "64") {
            PointerWidth::W64
        } else {
            PointerWidth::W32
        },
        triple,
        compiler,
    }
}

/// The library, built once, and its generated manifest.
struct Scratch(PathBuf, qrlib::Generated);

impl Scratch {
    fn new() -> Self {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "qcore-r07-literal-ffi-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("r07.h"), FFI_HEADER).unwrap();
        std::fs::write(dir.join("r07.c"), FFI_LIBRARY).unwrap();
        let archive = qrlib::static_library(&dir, "r07", &[dir.join("r07.c")], &[&dir]);
        let generated = qrlib::manifest(
            "r07",
            qcore_core::native_library::LinkageKind::Static,
            &archive,
            Some(&dir.join("r07.h")),
            &ffi_target(),
            &ffi_contracts(),
        );
        Self(dir, generated)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn extern_options() -> CompileOptions {
    CompileOptions {
        entry: None,
        extern_contracts: Some(BTreeMap::from([(
            "r07_literal_contracts.qv".to_owned(),
            extern_contracts(),
        )])),
        native_libraries: None,
        native_library_headers: None,
    }
}

fn compile(
    site: &Site,
    source: &str,
    target: &RecordedTarget,
    scratch: &Scratch,
) -> Result<CompiledModule, Vec<FileDiagnostic>> {
    let path = match site.options {
        Options::Ffi => scratch.0.join("main.qr").display().to_string(),
        _ => "r07_literal_routes.qr".to_owned(),
    };
    let options = match site.options {
        Options::Plain => CompileOptions::default(),
        Options::Ffi => CompileOptions {
            extern_contracts: Some(ffi_contracts()),
            native_libraries: Some(scratch.1.selection()),
            ..CompileOptions::default()
        },
        Options::Extern => extern_options(),
    };
    compile_files_for_target(&[SourceFile::new(path, source)], &options, Some(target))
}

/// One literal at one site: admitted on the site's profile, or refused with
/// the pinned code and message. Returns a failure description, if any.
fn check(
    site: &Site,
    ty: ScalarType,
    lit: &str,
    expect: Result<(), Refused>,
    target: &RecordedTarget,
    scratch: &Scratch,
) -> Option<String> {
    let source = (site.program)(ty, lit);
    let outcome = compile(site, &source, target, scratch);
    match (expect, outcome) {
        (Ok(()), Ok(module)) if module.execution_profile == site.profile => None,
        (Ok(()), Ok(module)) => Some(format!(
            "{} {ty} `{lit}` ({:?}): admitted on {:?}, not {:?}",
            site.id, target.pointer_width, module.execution_profile, site.profile
        )),
        (Ok(()), Err(errors)) => Some(format!(
            "{} {ty} `{lit}` ({:?}): refused {errors:?}\n{source}",
            site.id, target.pointer_width
        )),
        (Err(why), Ok(_)) => Some(format!(
            "{} {ty} `{lit}` ({:?}): admitted, expected a refusal ({why:?})",
            site.id, target.pointer_width
        )),
        (Err(why), Err(errors)) => {
            let (code, needle) = (site.refusal)(ty, lit, why);
            if errors
                .iter()
                .any(|d| d.code == code && d.message.contains(&needle))
            {
                None
            } else {
                Some(format!(
                    "{} {ty} `{lit}` ({:?}): expected {code} `{needle}`, got {errors:?}",
                    site.id, target.pointer_width
                ))
            }
        }
    }
}

/// Every site, every signed type it admits, both recorded widths: `MIN` and
/// `MAX` admitted, `MIN - 1` and `MAX + 1` refused at the pinned code and
/// message.
#[test]
fn every_signed_integer_site_admits_its_extrema_and_refuses_one_past() {
    let mut failures = Vec::new();
    let mut checked = 0usize;
    let scratch = Scratch::new();
    for site in sites() {
        for width in WIDTHS {
            let target = match site.options {
                Options::Ffi if target(width).pointer_width != ffi_target().pointer_width => {
                    continue;
                }
                Options::Ffi => ffi_target(),
                _ => target(width),
            };
            for &ty in site.integers {
                let (lo, hi) = ty.range(Some(&target)).unwrap();
                for (value, expect) in [
                    (lo, Ok(())),
                    (hi, Ok(())),
                    (lo - 1, Err(Refused::Below)),
                    (hi + 1, Err(Refused::Above)),
                ] {
                    checked += 1;
                    failures.extend(check(
                        &site,
                        ty,
                        &value.to_string(),
                        expect,
                        &target,
                        &scratch,
                    ));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {checked}:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // Twelve positions at both widths and the FFI one at the host's, five types,
    // four literals each: a dropped site or type fails here.
    assert_eq!(checked, (12 * 2 + 1) * 5 * 4);
}

/// The harness reports a move in either direction and a changed refusal.
#[test]
fn the_harness_reports_a_moved_outcome_or_message() {
    let sites = sites();
    let scalar = &sites[0];
    let scratch = Scratch::new();
    let w64 = target(PointerWidth::W64);
    // An admission where a refusal is pinned, and the converse.
    assert!(
        check(
            scalar,
            ScalarType::I8,
            "127",
            Err(Refused::Above),
            &w64,
            &scratch
        )
        .is_some()
    );
    assert!(check(scalar, ScalarType::I8, "128", Ok(()), &w64, &scratch).is_some());
    // The same refusal pinned at another type's message.
    assert!(
        check(
            scalar,
            ScalarType::I16,
            "128",
            Err(Refused::Above),
            &w64,
            &scratch
        )
        .is_some()
    );
    // And the pinned outcomes themselves pass.
    assert!(check(scalar, ScalarType::I8, "127", Ok(()), &w64, &scratch).is_none());
    assert!(
        check(
            scalar,
            ScalarType::I8,
            "128",
            Err(Refused::Above),
            &w64,
            &scratch
        )
        .is_none()
    );
    // `isize` takes its range from the record: 2^31 is past it at 32 bits only.
    let w32 = target(PointerWidth::W32);
    assert!(
        check(
            scalar,
            ScalarType::Isize,
            "2147483648",
            Err(Refused::Above),
            &w32,
            &scratch
        )
        .is_none()
    );
    assert!(
        check(
            scalar,
            ScalarType::Isize,
            "2147483648",
            Ok(()),
            &w64,
            &scratch
        )
        .is_none()
    );
}

/// Every site that reads float literals, at each float type it admits: the
/// largest finite and smallest subnormal magnitudes admitted in both
/// spellings, the decimal just past each rounding tie refused, both signs.
#[test]
fn every_float_site_admits_its_extrema_and_refuses_one_past() {
    let mut failures = Vec::new();
    let mut checked = 0usize;
    let scratch = Scratch::new();
    for site in sites() {
        for width in WIDTHS {
            let target = match site.options {
                Options::Ffi if target(width).pointer_width != ffi_target().pointer_width => {
                    continue;
                }
                Options::Ffi => ffi_target(),
                _ => target(width),
            };
            for &ty in site.floats {
                for bound in float_bounds(ty) {
                    for sign in ["", "-"] {
                        let lit = format!("{sign}{}", bound.text);
                        let expect = match bound.reads_as {
                            Some(_) => Ok(()),
                            None if bound.text.contains("e-") => Err(Refused::Zero),
                            None => Err(Refused::Infinite),
                        };
                        checked += 1;
                        failures.extend(check(&site, ty, &lit, expect, &target, &scratch));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {checked}:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // Eleven positions reading both float types and two reading `f64` only, at both
    // widths, and the FFI site at the host's: six boundary literals, two
    // signs, per type.
    assert_eq!(checked, ((11 * 2 + 2) * 2 + 2) * 6 * 2);
}

// ------------------------------------------------ the Lean reader's vectors

fn vectors() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/literal_reader.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.LiteralReader");
    file
}

/// The `QCore.LiteralReader.Reader` behind a site at a type.
fn reader(site: &Site, ty: ScalarType) -> &'static str {
    match (&site.id[..2], ty) {
        ("T1" | "T3" | "E1", ScalarType::I32) => "taskI32",
        ("B1", ScalarType::I32) => "bufferI32",
        _ => "wide",
    }
}

fn renderings() -> VectorFile {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/literal_rendering.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.LiteralRendering");
    file
}

/// Lean's rendered text of each value, by form, type and value.
fn lean_texts(file: &VectorFile) -> BTreeMap<(&str, &str, i128), &str> {
    file.tables
        .iter()
        .filter(|table| table.name.starts_with("text_"))
        .flat_map(|table| &table.vectors)
        .filter(|row| row.expected_bool())
        .map(|row| {
            (
                (row.str("form"), row.str("ty"), row.int("value")),
                row.str("text"),
            )
        })
        .collect()
}

/// The `QCore.LiteralRendering.Form` a site writes a value in.
fn form(site: &Site, ty: ScalarType, value: i128) -> &'static str {
    match (&site.id[..2], reader(site, ty)) {
        (_, "taskI32") => "taskI32",
        (_, "bufferI32") => "sharedI32",
        ("S1", _) if ty == ScalarType::I32 => "callsI32",
        ("X1" | "X5", _) => "externArgument",
        // A declared outcome is a bare number inside `i32`, its type's constant past it.
        ("X2", _) if i32::try_from(value).is_ok() => "bare",
        _ => "scalar",
    }
}

/// The text a site's C must hold: an argument or outcome is found with what surrounds it.
fn placed(site: &Site, ty: ScalarType, text: &str) -> String {
    match &site.id[..2] {
        "X1" => format!("q_expect_{ty}({text})"),
        "X5" => format!("q_close_{ty}(r1, {text})"),
        "X2" => format!("!= {text})"),
        _ => text.to_owned(),
    }
}

fn row_width(row: &VectorRow) -> PointerWidth {
    match row.str("width") {
        "w32" => PointerWidth::W32,
        "w64" => PointerWidth::W64,
        other => panic!("{}: unknown width {other}", row.id),
    }
}

/// What Lean reads: `Some(value)` when admitted.
fn lean_reading(row: &VectorRow) -> Option<i128> {
    let expected = row.expected_ctor();
    match expected.ctor {
        "none" => None,
        "some" => Some(expected.arg_int(0, &row.id)),
        other => panic!("{}: unknown decision {other}", row.id),
    }
}

/// A site's target for a row's width; `None` when the site cannot be checked
/// at it (the FFI route records the running compiler's).
fn site_target(site: &Site, width: PointerWidth) -> Option<RecordedTarget> {
    if site.options != Options::Ffi {
        return Some(target(width));
    }
    let host = ffi_target();
    (host.pointer_width == width).then_some(host)
}

/// Compare one row with one site; the refusal codes met go to `codes`.
fn differs(
    site: &Site,
    row: &VectorRow,
    ty: ScalarType,
    texts: &BTreeMap<(&str, &str, i128), &str>,
    target: &RecordedTarget,
    scratch: &Scratch,
    codes: &mut BTreeSet<String>,
) -> Option<String> {
    let text = row.str("text");
    let source = (site.program)(ty, text);
    let at = format!("{} {ty} `{text}` ({:?})", site.id, target.pointer_width);
    match (lean_reading(row), compile(site, &source, target, scratch)) {
        (None, Err(errors)) => {
            codes.extend(
                errors
                    .iter()
                    .map(|error| format!("{} {}", &site.id[..2], error.code)),
            );
            None
        }
        (None, Ok(_)) => Some(format!("{at}: admitted; Lean refuses")),
        (Some(value), Err(errors)) => Some(format!("{at}: Lean reads {value}; refused {errors:?}")),
        (Some(value), Ok(module)) => {
            let key = (form(site, ty, value), ty.name(), value);
            let constant = placed(site, ty, texts.get(&key).expect("a rendered value"));
            if module.execution_profile != site.profile {
                Some(format!("{at}: admitted on {:?}", module.execution_profile))
            } else if module
                .c_source
                .as_ref()
                .is_some_and(|c| c.contains(&constant))
            {
                None
            } else {
                Some(format!("{at}: the emitted C has no `{constant}`"))
            }
        }
    }
}

/// Every integer site against `QCore.LiteralReader.readAt`: same decision, and
/// an admitted spelling is written to the C as the value Lean reads.
#[test]
fn every_integer_site_decides_as_the_lean_reader() {
    let file = vectors();
    let renderings = renderings();
    let texts = lean_texts(&renderings);
    let scratch = Scratch::new();
    let mut checked = BTreeMap::<&str, usize>::new();
    let (mut failures, mut codes) = (Vec::new(), BTreeSet::new());
    let sites = sites();
    for site in sites.iter().filter(|site| !site.integers.is_empty()) {
        for table in file
            .tables
            .iter()
            .filter(|table| !["malformed", "extern_argument"].contains(&table.name.as_str()))
        {
            for row in &table.vectors {
                let ty = ScalarType::parse(row.str("ty")).expect("an integer type");
                if row.str("reader") != reader(site, ty) {
                    continue;
                }
                let Some(target) = site_target(site, row_width(row)) else {
                    continue;
                };
                *checked.entry(&site.id[..2]).or_default() += 1;
                failures.extend(differs(
                    site, row, ty, &texts, &target, &scratch, &mut codes,
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {checked:?}:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // 294 rows a site; the FFI one only at the host's width.
    let ffi = checked.remove("F1").unwrap();
    assert!(checked.len() == 12 && checked.values().all(|rows| *rows == 294));
    assert_eq!(ffi, 146);
    // The refusals met: the range codes pinned above, and past `i128`, where a
    // reader yields no literal, each route's shape refusals.
    assert_eq!(
        codes.iter().map(String::as_str).collect::<Vec<_>>(),
        [
            "B1 Q051", "B1 Q052", "B1 Q053", "B2 Q051", "B2 Q052", "B2 Q053", "C1 Q069", "C1 Q077",
            "E1 Q020", "E1 Q500", "F1 Q026", "F1 Q028", "F1 Q052", "F1 Q053", "S1 Q020", "T1 Q020",
            "T1 Q500", "T2 Q020", "T2 Q500", "T3 Q020", "T3 Q500", "X1 Q024", "X2 Q024", "X2 Q025",
            "X3 Q024", "X5 Q024",
        ]
    );
}

/// The rows the `wide` ones do not cover, at both extern argument sites: a `bool`
/// parameter, and every type with no recorded target, where an `isize`/`usize`
/// literal must be a value at both 32 and 64 bits (card
/// `SOURCE-WRONG-ACCEPTANCES`).
#[test]
fn extern_arguments_decide_as_the_lean_reader_with_and_without_a_target() {
    let file = vectors();
    let mut rows = 0;
    for row in &file.table("extern_argument").vectors {
        let ty = ScalarType::parse(row.str("ty")).expect("a scalar type");
        let recorded = row.ctor("target");
        let target = match recorded.ctor {
            "none" => None,
            "some" => Some(target(match recorded.arg_str(0, &row.id) {
                "w32" => PointerWidth::W32,
                "w64" => PointerWidth::W64,
                other => panic!("{}: unknown width {other}", row.id),
            })),
            other => panic!("{}: unknown target {other}", row.id),
        };
        let text = row.str("text");
        let options = extern_options();
        for source in [
            format!(
                "#import std.extern;\nextern fn q_expect_{ty}(value: {ty}) -> unit;\nfn main() -> unit effects {{ io }} {{\n    q_expect_{ty}({text});\n    return;\n}}\n"
            ),
            error_arm_program(ty, text),
        ] {
            rows += 1;
            // The success path of the error-arm program passes `0`, a value of
            // every type.
            let compiled = compile_files_for_target(
                &[SourceFile::new("r07_argument.qr", source.as_str())],
                &options,
                target.as_ref(),
            );
            match (lean_reading(row), compiled) {
                (Some(_), Ok(_)) => {}
                (None, Err(errors)) => assert!(
                    errors.iter().any(|error| error.code == "Q024"),
                    "{}: {errors:?}",
                    row.id
                ),
                (expected, compiled) => panic!(
                    "{}: Lean reads {expected:?}; admitted: {}\n{source}",
                    row.id,
                    compiled.is_ok()
                ),
            }
        }
    }
    // Four rows a type and target, and ten for `isize` and `usize` with none.
    assert_eq!(rows, 2 * ((9 + 2) * 4 + 2 * 10));
}

/// Why an `isize`/`usize` literal is refused with no recorded target: it is no
/// value at any width, or it needs the width to be known.
#[test]
fn a_target_width_argument_without_a_target_says_what_is_missing() {
    for (ty, text, reason) in [
        (ScalarType::Usize, "8", None),
        (ScalarType::Usize, "4294967295", None),
        (ScalarType::Isize, "-5", None),
        (
            ScalarType::Usize,
            "-5",
            Some("`-5` is not a value of `usize`"),
        ),
        (
            ScalarType::Usize,
            "18446744073709551616",
            Some("`18446744073709551616` is not a value of `usize`"),
        ),
        (ScalarType::Usize, "4294967296", Some("recorded target")),
        (ScalarType::Isize, "2147483648", Some("recorded target")),
    ] {
        for source in [
            extern_program(ty, &format!("    q_expect_{ty}({text});\n")),
            error_arm_program(ty, text),
        ] {
            let compiled = compile_files_for_target(
                &[SourceFile::new("r07_no_target.qr", source.as_str())],
                &extern_options(),
                None,
            );
            match (reason, compiled) {
                (None, Ok(module)) => {
                    assert!(module.c_source.unwrap().contains(text), "{ty} {text}");
                }
                (Some(reason), Err(errors)) => assert!(
                    errors
                        .iter()
                        .any(|error| error.code == "Q024" && error.message.contains(reason)),
                    "{ty} {text}: {errors:?}"
                ),
                (_, compiled) => panic!("{ty} {text}: admitted: {}", compiled.is_ok()),
            }
        }
    }
}

/// A bound scalar is passed at its own type only, in a call and in an error
/// arm (card `SOURCE-WRONG-ACCEPTANCES`): every pair of the integer types and
/// `bool` as Lean decides it, and the pairs with a float, which Lean's table has
/// no type for. The message names both types.
#[test]
fn bound_arguments_decide_as_lean_in_calls_and_error_arms() {
    let file = VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/scalar_positions.vectors.json"
    ));
    let mut pairs: Vec<(ScalarType, ScalarType, bool)> = file
        .table("bound")
        .vectors
        .iter()
        .map(|row| {
            let ty = |name| ScalarType::parse(row.str(name)).expect("a scalar type");
            (ty("declared"), ty("supplied"), row.expected_bool())
        })
        .collect();
    assert_eq!(pairs.len(), 121);
    for float in FLOATS {
        for ty in SIGNED.iter().chain(&UNSIGNED).chain(&[ScalarType::Bool]) {
            pairs.extend([(float, *ty, false), (*ty, float, false)]);
        }
        pairs.extend(FLOATS.map(|other| (float, other, float == other)));
    }
    assert_eq!(pairs.len(), 169);
    let recorded = target(PointerWidth::W64);
    for (declared, supplied, admitted) in pairs {
        let zero = zero(declared);
        let externs = format!(
            "#import std.extern;\nerror Failure {{ Failed; }}\nextern fn q_open(size: i32) -> ptr<mut, u8>;\nextern fn q_seq_{supplied}() -> {supplied};\nextern fn q_expect_{declared}(value: {declared}) -> unit;\nextern fn q_close_{declared}(buffer: ptr<mut, u8>, value: {declared}) -> unit;\nfn main() -> unit effects {{ io, alloc, mut }} {{\n    let n = q_seq_{supplied}();\n"
        );
        let call = format!("{externs}    q_expect_{declared}(n);\n    return;\n}}\n");
        let arm = format!(
            "{externs}    let a = q_open(1) succeeds true else raise Failure;\n    let b = q_open(2) succeeds false else q_close_{declared}(move a, n) raise Failure;\n    q_close_{declared}(move b, {zero});\n    q_close_{declared}(move a, {zero});\n    return;\n}}\n"
        );
        for source in [call, arm] {
            let compiled = compile_files_for_target(
                &[SourceFile::new("r07_bound.qr", source.as_str())],
                &extern_options(),
                Some(&recorded),
            );
            match compiled {
                Ok(_) => assert!(admitted, "admitted:\n{source}"),
                Err(errors) => {
                    assert!(!admitted, "{errors:?}\n{source}");
                    assert!(
                        errors.len() == 1
                            && errors[0].code == "Q024"
                            && errors[0].message.contains(&format!("`{declared}`"))
                            && errors[0].message.contains(&format!("`{supplied}`")),
                        "{errors:?}\n{source}"
                    );
                }
            }
        }
    }
}

/// The program that was admitted: C converted 300 to 44 at the `u8` parameter.
#[test]
fn an_error_arm_does_not_narrow_a_bound_value() {
    let program = |value: &str| {
        error_arm_program(ScalarType::U8, "n")
            .replace("    let a =", &format!("    let n = {value};\n    let a ="))
    };
    let compile = |source: String| {
        compile_files_for_target(
            &[SourceFile::new("r07_arm.qr", source.as_str())],
            &extern_options(),
            None,
        )
    };
    let errors = compile(program("300")).expect_err("an i32 at a u8 parameter");
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert_eq!(errors[0].code, "Q024");
    // The right type is still passed.
    let source = error_arm_program(ScalarType::I32, "n")
        .replace("    let a =", "    let n = 300;\n    let a =");
    compile(source).expect("an i32 at an i32 parameter");
}

/// Texts that spell no number are refused at every integer site.
#[test]
fn malformed_spellings_are_refused_at_every_integer_site() {
    let file = vectors();
    let scratch = Scratch::new();
    let mut admitted = Vec::new();
    for site in sites().iter().filter(|site| !site.integers.is_empty()) {
        for row in &file.table("malformed").vectors {
            let ty = ScalarType::parse(row.str("ty")).expect("an integer type");
            let target = match site.options {
                Options::Ffi => ffi_target(),
                _ => target(row_width(row)),
            };
            assert_eq!(lean_reading(row), None, "{}", row.id);
            let source = (site.program)(ty, row.str("text"));
            if compile(site, &source, &target, &scratch).is_ok() {
                admitted.push(format!("{} {}", &site.id[..2], row.id));
            }
        }
    }
    // `--1` is no literal, but an operand that is an expression reads it as the
    // negation of `-1`: S1's, and since card W48-QR-VALUE-STATEMENT-EXPRESSIONS
    // the value statements of the extern, task, buffer and string
    // routes. Every other site takes a literal only.
    assert_eq!(
        admitted,
        [
            "S1 two_signs",
            "X3 two_signs",
            "T2 two_signs",
            "B2 two_signs",
            "C1 two_signs"
        ]
    );
}

/// The text of one rendering row as the compiler writes it: does its emission
/// hold exactly this text for this value?
fn compiler_writes(row: &VectorRow, sites: &[Site], scratch: &Scratch) -> bool {
    let ty = ScalarType::parse(row.str("ty")).expect("a scalar type");
    let (value, text) = (row.int("value"), row.str("text"));
    let id = match row.str("form") {
        "scalar" => return qcore_core::scalar_types::c_literal(ty, value) == text,
        "sourceI32" => {
            let source = format!("fn main() -> i32 {{ return {value}; }}\n");
            let module = compile_files_for_target(
                &[SourceFile::new("r07_return.qr", source)],
                &CompileOptions::default(),
                None,
            )
            .unwrap_or_else(|errors| panic!("{}: {errors:?}", row.id));
            return module.c_source.unwrap().contains(&format!("= {text};"));
        }
        "taskI32" => "T1",
        "callsI32" => "S1",
        // The shared renderer itself, then a route that calls it.
        "sharedI32"
            if (qcore_core::scalar_types::c_i32_constant(value.try_into().unwrap()) == text)
                != row.expected_bool() =>
        {
            return !row.expected_bool();
        }
        "sharedI32" => "B1",
        "bare" => "X2",
        "externArgument" => "X1",
        other => panic!("{}: unknown form {other}", row.id),
    };
    let site = sites.iter().find(|site| site.id.starts_with(id)).unwrap();
    let source = (site.program)(ty, &value.to_string());
    let module = compile(site, &source, &target(PointerWidth::W64), scratch)
        .unwrap_or_else(|errors| panic!("{}: {errors:?}", row.id));
    module.c_source.unwrap().contains(&placed(site, ty, text))
}

/// Every rendered form, `scalar_types::c_literal` directly and the others in
/// the C their route emits, is the text `QCore.LiteralRendering` renders.
#[test]
fn rendered_integer_literals_match_the_lean_text() {
    let file = renderings();
    let (sites, scratch) = (sites(), Scratch::new());
    let mut rows = 0;
    for table in file.tables.iter().filter(|t| t.name.starts_with("text_")) {
        rows += file
            .assert_table(
                &table.name,
                |row| compiler_writes(row, &sites, &scratch),
                VectorRow::expected_bool,
            )
            .len();
    }
    assert_eq!(rows, 291);
}

/// The declared C reading against the host's Clang, on every row Lean reads:
/// the compiled constant has the value, and the type for a form that has one.
/// A measurement of one compiler, not part of the theorem.
#[cfg(unix)]
#[test]
fn the_host_compiler_reads_rendered_literals_as_lean_does() {
    use std::process::Command;
    let file = renderings();
    let texts = lean_texts(&file);
    let host = if cfg!(target_pointer_width = "64") {
        "w64"
    } else {
        "w32"
    };
    let mut body = String::new();
    let mut expected = String::new();
    for row in file
        .tables
        .iter()
        .filter(|table| table.name.starts_with("value_"))
        .flat_map(|table| &table.vectors)
        .filter(|row| row.expected_bool() && row.str("width") == host)
    {
        let ty = ScalarType::parse(row.str("ty")).unwrap();
        let (form, value) = (row.str("form"), row.int("value"));
        let text = texts[&(form, ty.name(), value)];
        let c_type = qcore_core::scalar_types::c_type(ty);
        if form == "bare" || form == "externArgument" {
            body.push_str(&format!("    {{ {c_type} x = {text}; SHOW(x); }}\n"));
        } else {
            body.push_str(&format!(
                "    _Static_assert(_Generic({text}, {c_type}: 1, default: 0), \"type\");\n    SHOW({text});\n"
            ));
        }
        expected.push_str(&format!("{value}\n"));
    }
    let scratch = Scratch::new();
    let (c, binary) = (scratch.0.join("rendered.c"), scratch.0.join("rendered"));
    std::fs::write(
        &c,
        format!(
            "#include <inttypes.h>\n#include <stddef.h>\n#include <stdint.h>\n#include <stdio.h>\n\
             #define SHOW(e) ((e) > 0 ? printf(\"%\" PRIuMAX \"\\n\", (uintmax_t)(e)) : printf(\"%\" PRIdMAX \"\\n\", (intmax_t)(e)))\n\
             int main(void) {{\n{body}    return 0;\n}}\n"
        ),
    )
    .unwrap();
    let clang = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into());
    let built = Command::new(clang)
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
        .arg(&c)
        .arg("-o")
        .arg(&binary)
        .output()
        .expect("Clang is required for this native check");
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let run = Command::new(&binary).output().unwrap();
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), expected);
}
