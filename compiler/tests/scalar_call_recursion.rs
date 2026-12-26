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

//! Card `CONF-18`: recursion on `source.scalar-calls.v1` under the route's
//! budget rule (`qcore_core::scalar_calls::recursion_decision`, Lean
//! `QCore.ScalarCallRecursion`).
//!
//! A function in a cycle of the call graph (a self-call included) is admitted
//! when the module's closed entry run completes within the route's bounds —
//! call depth 64, 100000 invocations, 100000 evaluated expressions — and
//! invokes every recursive function. The emitted C repeats that run. A
//! library module publishes no closed run, so its recursion needs a checked
//! termination measure of capped depth, as does a recursive function the run
//! never invokes (card `SCALAR-CALL-RECURSION-TERMINATION-MEASURE`,
//! `qcore_core::scalar_call_measure`). The effect rows close over a recursive
//! component as a unit.
//!
//! The same card admits the field write `NAME.PATH = EXPR;` of a record local
//! (tracker `W48-QR-SCALAR-CALLS-FIELD-WRITE`) under a row that infers or
//! declares `mut` (Lean `QCore.ScalarCallsFieldWrite`).
//!
//! The decision vectors bind the Rust decisions to Lean:
//! `crates/qcore-core/tests/vectors/scalar_call_recursion.vectors.json` and
//! `scalar_calls_field_write.vectors.json`.

#[path = "../../crates/qcore-c-gateway/tests/support/decision_vectors.rs"]
mod decision_vectors;
#[cfg(windows)]
#[path = "../../tests/support/windows_c.rs"]
mod windows_c;

use qcore_compiler::{
    CheckedSourceModule, CompileOptions, SourceExecutionProfile, SourceFile, compile_files,
};
use qcore_core::cfg::ExecutionOutcome;
use qcore_core::scalar_call_measure::{Guard, measured_frames, narrow};
use qcore_core::scalar_calls::{
    ArithmeticError, Checked, MAX_CALLS, MAX_DEPTH, Outcome, RecursionDecision, measured_decision,
    mut_row_admitted, recursion_decision,
};

fn compile(s: &str) -> Result<qcore_compiler::CompiledModule, Vec<qcore_compiler::FileDiagnostic>> {
    compile_files(
        &[SourceFile::new("recursion.qr", s)],
        &CompileOptions::default(),
    )
}

fn refuse(s: &str, needle: &str) {
    let e = compile(s).expect_err("refused");
    assert!(
        e.iter()
            .any(|e| e.code == "Q020" && e.message.contains(needle)),
        "{needle}: {e:?}"
    );
}

fn native_run(source: &str, tag: &str) -> std::process::Output {
    #[cfg(windows)]
    {
        let _ = tag;
        windows_c::run_msvc(source, None, &[])
    }
    #[cfg(unix)]
    {
        use std::{fs, process::Command};
        let dir = std::env::temp_dir().join(format!(
            "qcore-scalar-recursion-{tag}-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("main.c"), source).unwrap();
        let compiler = std::env::var("QCORE_CLANG").unwrap_or("clang".into());
        let built = Command::new(compiler)
            .args([
                "-std=c11",
                "-Wall",
                "-Wextra",
                "-Werror",
                "-fsanitize=address,undefined",
                "-fno-sanitize-recover=all",
            ])
            .arg(dir.join("main.c"))
            .arg("-o")
            .arg(dir.join("main"))
            .output()
            .expect("Clang is required for this native check");
        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );
        let output = Command::new(dir.join("main")).output().unwrap();
        fs::remove_dir_all(dir).unwrap();
        output
    }
}

/// `guard(n)` raises `DivisionByZero` exactly at `n == 0`: the route's only
/// conditional is a `match` on a call that may raise, so a recursion's base
/// case is that arm.
const GUARD: &str =
    "fn guard(n: i32) -> i32 effects { throws<ArithmeticError> } { return 1 / n; }\n";

fn sum_program(n: i32) -> String {
    format!(
        "#import std.fmt;\n#import std.io;\n{GUARD}\
fn sum(n: i32) -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    match guard(n) {{\n\
        Result::Ok {{ value: _g }} => {{ let rest = sum(n - 1)?; return n + rest; }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}\n\
}}\n\
fn main() -> i32 effects {{ io }} {{\n\
    match sum({n}) {{\n\
        Result::Ok {{ value: total }} => {{ print dec total; return 0; }}\n\
        Result::Err {{ error: _f }} => {{ return 1; }}\n\
    }}\n\
}}\n"
    )
}

fn lines(m: &qcore_compiler::CompiledModule) -> Vec<String> {
    m.extern_observation.clone().unwrap_or_default()
}

#[test]
fn self_recursion_within_the_budget_is_admitted_and_runs_natively() {
    let m = compile(&sum_program(10)).expect("a bounded self-recursion is admitted");
    assert_eq!(m.execution_profile, SourceExecutionProfile::ScalarCallsV1);
    let CheckedSourceModule::ScalarCalls(checked) = &m.checked else {
        panic!("scalar-call checker result")
    };
    // `sum` is the one recursive function (ids: guard 0, sum 1, main 2).
    assert_eq!(checked.recursive().iter().copied().collect::<Vec<_>>(), [1]);
    assert_eq!(lines(&m), ["out: 55"]);
    assert!(matches!(
        m.reference_observation.as_ref().unwrap().outcome,
        ExecutionOutcome::Ok { value: 0, .. }
    ));
    let o = native_run(m.c_source.as_ref().unwrap(), "sum");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "55\n");
    assert!(o.stderr.is_empty());
}

#[test]
fn the_deepest_admitted_run_and_the_first_refused_one() {
    // `main` is depth 0, `sum(n)` depth 1, … , `sum(0)` depth n+1, and its
    // `guard(0)` depth n+2: the route admits nested depth 64 and refuses 65.
    let m = compile(&sum_program(62)).expect("depth 64 is admitted");
    let total = (0..=62).sum::<i32>();
    assert_eq!(lines(&m), [format!("out: {total}")]);
    let o = native_run(m.c_source.as_ref().unwrap(), "deep");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout), format!("{total}\n"));
    refuse(&sum_program(63), "scalar call depth exceeded");
}

#[test]
fn mutual_recursion_within_the_budget_is_admitted() {
    let program = format!(
        "#import std.fmt;\n#import std.io;\n{GUARD}\
fn even(n: i32) -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    match guard(n) {{\n\
        Result::Ok {{ value: _g }} => {{ let r = odd(n - 1)?; return r; }}\n\
        Result::Err {{ error: _e }} => {{ return 1; }}\n\
    }}\n\
}}\n\
fn odd(n: i32) -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    match guard(n) {{\n\
        Result::Ok {{ value: _g }} => {{ let r = even(n - 1)?; return r; }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}\n\
}}\n\
fn main() -> i32 effects {{ io, throws<ArithmeticError> }} {{\n\
    let a = even(10)?;\n\
    let b = even(7)?;\n\
    print dec a;\n\
    print dec b;\n\
    return 0;\n\
}}\n"
    );
    let m = compile(&program).expect("a bounded mutual recursion is admitted");
    let CheckedSourceModule::ScalarCalls(checked) = &m.checked else {
        panic!("scalar-call checker result")
    };
    assert_eq!(
        checked.recursive().iter().copied().collect::<Vec<_>>(),
        [1, 2]
    );
    assert_eq!(lines(&m), ["out: 1", "out: 0"]);
    let o = native_run(m.c_source.as_ref().unwrap(), "parity");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "1\n0\n");
}

#[test]
fn recursion_without_a_base_case_refuses_at_the_depth_bound() {
    refuse(
        "fn down(n: i32) -> i32 { return down(n - 1); } fn main() -> i32 { return down(5); }",
        "scalar call depth exceeded",
    );
    refuse(
        "fn a(n: i32) -> i32 { return b(n); } fn b(n: i32) -> i32 { return a(n); } fn main() -> i32 { return a(1); }",
        "scalar call depth exceeded",
    );
}

#[test]
fn a_recursive_function_the_closed_run_never_invokes_refuses() {
    // Uncalled, and called only from an untaken arm.
    refuse(
        "fn bad() -> i32 { return bad() + 1; } fn main() -> i32 { return 0; }",
        "the closed entry run never invokes it",
    );
    refuse(
        &format!(
            "{GUARD}\
fn spin(n: i32) -> i32 {{ return spin(n); }}\n\
fn main() -> i32 {{\n\
    match guard(0) {{\n\
        Result::Ok {{ value: _g }} => {{ return spin(1); }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}\n\
}}\n"
        ),
        "the closed entry run never invokes it",
    );
}

#[test]
fn a_library_module_has_no_closed_run_so_its_recursion_refuses() {
    refuse(
        &format!(
            "module library;\n{GUARD}\
fn sum(n: i32) -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    match guard(n) {{\n\
        Result::Ok {{ value: _g }} => {{ let rest = sum(n - 1)?; return n + rest; }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}\n\
}}\n"
        ),
        "a library module publishes no closed run",
    );
    // `guard` is no base case for a negative `n`, so there is no measure.
    // The non-recursive library keeps its admission.
    assert!(compile("module library; fn inc(x: i32) -> i32 { return x + 1; }").is_ok());
}

#[test]
fn effect_rows_close_over_a_recursive_component() {
    // `noisy` prints and calls `quiet`, which calls `noisy` back: `quiet`
    // derives `io` through the cycle, so its explicit empty row refuses.
    let program = |row: &str| {
        format!(
            "#import std.fmt;\n#import std.io;\n{GUARD}\
fn noisy(n: i32) -> i32 effects {{ io, throws<ArithmeticError> }} {{\n\
    print dec n;\n\
    match guard(n) {{\n\
        Result::Ok {{ value: _g }} => {{ let r = quiet(n - 1)?; return r; }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}\n\
}}\n\
fn quiet(n: i32) -> i32 effects {{ {row} }} {{\n\
    let r = noisy(n)?;\n\
    return r;\n\
}}\n\
fn main() -> i32 effects {{ io, throws<ArithmeticError> }} {{ let v = quiet(2)?; return v; }}\n"
        )
    };
    refuse(
        &program("throws<ArithmeticError>"),
        "io effect required by print or a source callee is not permitted",
    );
    let m = compile(&program("io, throws<ArithmeticError>")).expect("the row declares io");
    assert_eq!(lines(&m), ["out: 2", "out: 1", "out: 0"]);
    let CheckedSourceModule::ScalarCalls(checked) = &m.checked else {
        panic!("scalar-call checker result")
    };
    assert!(checked.io_functions().contains(&1) && checked.io_functions().contains(&2));
}

#[test]
fn float_effects_close_over_a_recursive_component() {
    // `cmp` orders floats (`partial_ord`) and is in a cycle with `relay`:
    // `relay` derives `partial_ord` through the cycle and must declare it.
    let program = |row: &str| {
        format!(
            "{GUARD}\
fn cmp(n: i32) -> i32 effects {{ partial_ord, throws<ArithmeticError> }} {{\n\
    let lt = 1.0 < 2.0;\n\
    match guard(n) {{\n\
        Result::Ok {{ value: _g }} => {{ let r = relay(n - 1)?; return r; }}\n\
        Result::Err {{ error: _e }} => {{ return 7; }}\n\
    }}\n\
}}\n\
fn relay(n: i32) -> i32 effects {{ {row} }} {{ let r = cmp(n)?; return r; }}\n\
fn main() -> i32 effects {{ partial_ord, throws<ArithmeticError> }} {{ let v = relay(3)?; return v; }}\n"
        )
    };
    refuse(&program("throws<ArithmeticError>"), "derive `partial_ord`");
    let m = compile(&program("partial_ord, throws<ArithmeticError>")).expect("declared");
    assert!(matches!(
        m.reference_observation.unwrap().outcome,
        ExecutionOutcome::Ok { value: 7, .. }
    ));
}

/// A chain of zero-argument `match` calls evaluates no expression of its own,
/// so the step bound alone never stopped it; `MAX_CALLS` does. `f_k` calls
/// `f_{k-1}` twice, so `f_k` makes `2^(k+1) - 1` invocations.
fn doubling(k: usize) -> String {
    let mut s = String::from(
        "fn f0() -> i32 effects { throws<ArithmeticError> } { raise ArithmeticError::Overflow; }\n",
    );
    for i in 1..=k {
        let p = i - 1;
        s.push_str(&format!(
            "fn f{i}() -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    match f{p}() {{\n\
        Result::Ok {{ value: _a }} => {{ raise ArithmeticError::Overflow; }}\n\
        Result::Err {{ error: _b }} => {{\n\
            match f{p}() {{\n\
                Result::Ok {{ value: _c }} => {{ raise ArithmeticError::Overflow; }}\n\
                Result::Err {{ error: _d }} => {{ raise ArithmeticError::Overflow; }}\n\
            }}\n\
        }}\n\
    }}\n\
}}\n"
        ));
    }
    s.push_str(&format!(
        "fn main() -> i32 {{\n    match f{k}() {{\n        Result::Ok {{ value: _v }} => {{ return 0; }}\n        Result::Err {{ error: _e }} => {{ return 1; }}\n    }}\n}}\n"
    ));
    s
}

#[test]
fn the_call_count_bound_stops_a_call_tree_the_step_bound_does_not() {
    // 2^16 - 1 + 1 (main) invocations fit; 2^17 do not.
    const { assert!((1usize << 16) < MAX_CALLS && (1usize << 17) > MAX_CALLS) };
    let m = compile(&doubling(15)).expect("65536 invocations are admitted");
    assert!(matches!(
        m.reference_observation.unwrap().outcome,
        ExecutionOutcome::Ok { value: 1, .. }
    ));
    refuse(&doubling(16), "scalar call count bound exceeded");
}

#[test]
fn the_budget_rule_decision_matches_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/scalar_call_recursion.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.ScalarCallRecursion");
    let mut harness = file.harness();
    let rows = harness.assert_table(
        "recursion_decision",
        |row| {
            decision_name(recursion_decision(
                row.bool("recursive"),
                row.bool("executable"),
                row.bool("run_completed"),
                row.bool("every_recursive_reached"),
            ))
            .to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(rows.len(), 16);
    // Card `SCALAR-CALL-RECURSION-TERMINATION-MEASURE`.
    let rows = harness.assert_table(
        "narrow",
        |row| {
            let guard = row.ctor("guard");
            let guard = match guard.ctor {
                "add" => Guard::Add(guard.arg_int(0, &row.id)),
                "sub" => Guard::Sub(guard.arg_int(0, &row.id)),
                "divisor" => Guard::Divisor,
                other => panic!("{other}"),
            };
            narrow(
                guard,
                row.int("type_min"),
                row.int("type_max"),
                row.int("low"),
                row.int("high"),
            )
        },
        |row| row.expected_pair_int(),
    );
    assert_eq!(rows.len(), 16);
    let rows = harness.assert_table(
        "measured_frames",
        |row| {
            measured_frames(
                row.int("step"),
                row.int("low"),
                row.int("high"),
                row.int("type_min"),
            )
        },
        |row| row.expected_int(),
    );
    assert_eq!(rows.len(), 17);
    let rows = harness.assert_table(
        "measured_decision",
        |row| {
            let budget = [
                RecursionDecision::Admitted,
                RecursionDecision::RefuseLibrary,
                RecursionDecision::RefuseRun,
                RecursionDecision::RefuseUnreached,
            ]
            .into_iter()
            .find(|d| decision_name(*d) == row.str("budget"))
            .expect("a decision");
            decision_name(measured_decision(budget, row.bool("measured"))).to_owned()
        },
        |row| row.expected_str().to_owned(),
    );
    assert_eq!(rows.len(), 8);
    harness.finish();
}

fn decision_name(decision: RecursionDecision) -> &'static str {
    match decision {
        RecursionDecision::Admitted => "admitted",
        RecursionDecision::RefuseLibrary => "refuseLibrary",
        RecursionDecision::RefuseRun => "refuseRun",
        RecursionDecision::RefuseUnreached => "refuseUnreached",
    }
}

// ----- the termination measure (SCALAR-CALL-RECURSION-TERMINATION-MEASURE)

/// `positive` raises exactly at 0 and `capped` exactly above 62.
const U8_GUARDS: &str = "\
fn positive(n: u8) -> u8 effects { throws<ArithmeticError> } { return n - 1; }\n\
fn capped(n: u8) -> u8 effects { throws<ArithmeticError> } { return n + (255 - 62); }\n";

/// A `u8` function `f` (id 2, after its guards) with the body given.
fn u8_library(body: &str) -> String {
    format!(
        "module library;\n{U8_GUARDS}\
fn f(n: u8) -> i32 effects {{ throws<ArithmeticError> }} {{\n{body}\n}}\n"
    )
}

/// The capped sum whose recursive argument is `argument`.
fn capped_sum(argument: &str) -> String {
    u8_library(&format!(
        "    let _c = capped(n)?;\n\
    match positive(n) {{\n\
        Result::Ok {{ value: m }} => {{ let rest = f({argument})?; return (n as i32) + rest + (m as i32) - (m as i32); }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}"
    ))
}

fn library(source: &str) -> Checked {
    let m = compile(source).unwrap_or_else(|e| panic!("admitted: {e:?}\n{source}"));
    assert!(m.c_source.is_none(), "a library module emits no C");
    let CheckedSourceModule::ScalarCalls(checked) = m.checked else {
        panic!("scalar-call checker result")
    };
    *checked
}

const NO_MEASURE: &str = "it has no measure";
const NO_GUARD: &str = "no guard on its measure dominates every recursive call";

#[test]
fn a_library_recursion_with_a_capped_measure_is_admitted_for_every_argument() {
    let checked = library(&capped_sum("n - 1"));
    assert_eq!(checked.recursive().iter().copied().collect::<Vec<_>>(), [2]);
    // `f(62)` nests 63 frames of `f` and one guard: exactly the bound. Every
    // argument of the type ends within the evaluator's own bounds.
    for n in 0..=255i128 {
        let want = if n <= 62 {
            Outcome::Value(Some(n * (n + 1) / 2))
        } else {
            Outcome::Raised(ArithmeticError::Overflow)
        };
        assert_eq!(checked.invoke(2, &[n]).unwrap(), want, "f({n})");
    }
}

#[test]
fn a_signed_measure_needs_a_floor_and_a_cap() {
    // `floor` raises below 0, `capped` above 62; `nonzero` then leaves 1..=62.
    let program = |guards: &str| {
        format!(
            "module library;\n\
fn floor(n: i32) -> i32 effects {{ throws<ArithmeticError> }} {{ return n + (-2147483647 - 1); }}\n\
fn capped(n: i32) -> i32 effects {{ throws<ArithmeticError> }} {{ return 2147483585 + n; }}\n\
fn nonzero(n: i32) -> i32 effects {{ throws<ArithmeticError> }} {{ return 1 % n; }}\n\
fn f(n: i32) -> i32 effects {{ throws<ArithmeticError> }} {{\n{guards}\
    match nonzero(n) {{\n\
        Result::Ok {{ value: _g }} => {{ let rest = f(n - 1)?; return n + rest; }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}\n\
}}\n"
        )
    };
    let checked = library(&program("    floor(n)?;\n    capped(n)?;\n"));
    let extremes = [i128::from(i32::MIN), i128::from(i32::MAX)];
    for n in (-70..=70).chain(extremes) {
        let want = if (0..=62).contains(&n) {
            Outcome::Value(Some(n * (n + 1) / 2))
        } else {
            Outcome::Raised(ArithmeticError::Overflow)
        };
        assert_eq!(checked.invoke(3, &[n]).unwrap(), want, "f({n})");
    }
    // Without the floor a negative `n` descends to `i32`'s minimum.
    refuse(&program("    capped(n)?;\n"), NO_GUARD);
    // Without the cap it terminates, 2^31 frames deep.
    refuse(
        &program("    floor(n)?;\n"),
        "its proved bound is 2147483648 nested frames",
    );
}

#[test]
fn termination_without_a_depth_cap_refuses() {
    let program = |cap: u32| capped_sum("n - 1").replace("255 - 62", &format!("255 - {cap}"));
    assert_eq!(MAX_DEPTH, 64);
    library(&program(62));
    refuse(&program(63), "its proved bound is 65 nested frames");
    refuse(&program(255), "its proved bound is 256 nested frames");
    // A larger step reaches the base case of an uncapped `u8` soon enough.
    let stepped = |k: u32| {
        u8_library(&format!(
            "    match positive(n) {{\n\
        Result::Ok {{ value: _m }} => {{ let _g = low(n)?; let rest = f(n - {k})?; return 1 + rest; }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}"
        )) + &format!(
            "fn low(n: u8) -> u8 effects {{ throws<ArithmeticError> }} {{ return n - {k}; }}\n"
        )
    };
    let checked = library(&stepped(5));
    for n in 0..=255i128 {
        let want = if n % 5 == 0 {
            Outcome::Value(Some(n / 5))
        } else {
            Outcome::Raised(ArithmeticError::Overflow)
        };
        assert_eq!(checked.invoke(2, &[n]).unwrap(), want, "f({n})");
    }
    refuse(&stepped(4), "nested frames");
    // A caller's frames count: `f` alone fills the bound.
    let called = format!(
        "{}fn top(n: u8) -> i32 effects {{ throws<ArithmeticError> }} {{ let r = f(n)?; return r; }}\n",
        capped_sum("n - 1")
    );
    refuse(&called, "its proved bound is 65 nested frames");
    library(&called.replace("255 - 62", "255 - 61"));
}

#[test]
fn every_call_site_counts_toward_the_depth() {
    // The second call is lowered by more, from higher, under a lower cap; the
    // bound takes the least step and the whole interval of both.
    let program = |cap: u8| {
        u8_library(
            "    let _c = capped(n)?;\n    let _p = positive(n)?;\n    let a = f(n - 1)?;\n    let _l = five(n)?;\n    let _t = ten(n)?;\n    let b = f(n - 5)?;\n    return a + b;",
        )
        .replace("255 - 62", &format!("255 - {cap}"))
            + "fn five(n: u8) -> u8 effects { throws<ArithmeticError> } { return n - 5; }\n\
fn ten(n: u8) -> u8 effects { throws<ArithmeticError> } { return n + 245; }\n"
    };
    library(&program(62));
    refuse(&program(63), "its proved bound is 65 nested frames");
}

#[test]
fn an_argument_that_does_not_decrease_refuses() {
    for argument in ["n", "n + 1", "n - 0", "n - m", "n / 2", "m", "7", "1 - n"] {
        refuse(&capped_sum(argument), NO_MEASURE);
    }
    // A value rebound before the call is not the parameter, even lowered. A
    // second binding of `n` itself is refused before this rule.
    let rebound = |name: &str| {
        u8_library(&format!(
            "    let _c = capped(n)?;\n    let _p = positive(n)?;\n    let {name} = n + 1;\n    let r = f({name} - 1)?;\n    return r;"
        ))
    };
    refuse(&rebound("k"), NO_MEASURE);
    let e = compile(&rebound("n")).expect_err("shadowing");
    assert!(
        e.iter()
            .any(|e| e.message.contains("duplicate or shadowing local")),
        "{e:?}"
    );
    // One lowered call does not excuse another.
    refuse(
        &u8_library(
            "    let _c = capped(n)?;\n    let _p = positive(n)?;\n    let a = f(n - 1)?;\n    let b = f(n)?;\n    return a + b;",
        ),
        NO_MEASURE,
    );
    // The measure keeps its own position.
    let two = |arguments: &str| {
        format!(
            "module library;\n{U8_GUARDS}\
fn f(a: u8, b: u8) -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    capped(a)?;\n    capped(b)?;\n    positive(a)?;\n    positive(b)?;\n\
    let r = f({arguments})?;\n    return r;\n}}\n"
        )
    };
    refuse(&two("b - 1, a - 1"), NO_MEASURE);
    library(&two("b, b - 1"));
    library(&two("a - 1, 255"));
    // A float decreases and has no smallest step.
    refuse(
        "module library;\nfn f(x: f64) -> i32 { return f(x - 1.0); }\n",
        NO_MEASURE,
    );
}

#[test]
fn a_guard_that_does_not_dominate_the_call_refuses() {
    let call = "let r = f(n - 1)?;";
    let body = |lines: &str| u8_library(&format!("    let _c = capped(n)?;\n{lines}"));
    library(&body(&format!(
        "    let _p = positive(n)?;\n    {call}\n    return r;"
    )));
    // No base case at all: the decrement of 0 would leave `u8`.
    refuse(&body(&format!("    {call}\n    return r;")), NO_GUARD);
    // After the call, and later in the call's own expression.
    refuse(
        &body(&format!(
            "    {call}\n    let _p = positive(n)?;\n    return r;"
        )),
        NO_GUARD,
    );
    refuse(
        &body("    let r = (f(n - 1)? as u8) + positive(n)?;\n    return r as i32;"),
        NO_GUARD,
    );
    // On the arm where the guard raised.
    refuse(
        &body(&format!(
            "    match positive(n) {{\n        Result::Ok {{ value: _m }} => {{ return 0; }}\n        Result::Err {{ error: _e }} => {{ {call} return r; }}\n    }}"
        )),
        NO_GUARD,
    );
    // A guard on another value, or a function that is not one of the shapes.
    refuse(
        &body(&format!(
            "    let k = n / 2;\n    let _p = positive(k)?;\n    {call}\n    return r;"
        )),
        NO_GUARD,
    );
    let other = |guard: &str| {
        body(&format!(
            "    let _p = other(n)?;\n    {call}\n    return r;"
        )) + guard
    };
    library(&other(
        "fn other(q: u8) -> u8 effects { throws<ArithmeticError> } { return 9 / q; }\n",
    ));
    // Statements before its `return` do not make a guard less of one.
    library(&other(
        "fn other(q: u8) -> u8 effects { throws<ArithmeticError> } { let k = 200 / q; return q - 1; }\n",
    ));
    for guard in [
        "fn other(q: u8) -> u8 effects { throws<ArithmeticError> } { return q / 9; }\n",
        "fn other(q: u8) -> u8 effects { throws<ArithmeticError> } { return 255 - q; }\n",
        "fn other(q: u8) -> u8 effects { throws<ArithmeticError> } { return q * 1; }\n",
        "fn other(q: u8) -> u8 effects { throws<ArithmeticError> } { let k = q; return k - 1; }\n",
    ] {
        refuse(&other(guard), NO_GUARD);
    }
}

#[test]
fn mutual_recursion_has_no_measure() {
    let half = |name: &str, other: &str| {
        format!(
            "fn {name}(n: u8) -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    let _c = capped(n)?;\n    let _p = positive(n)?;\n    let r = {other}(n - 1)?;\n    return r;\n}}\n"
        )
    };
    refuse(
        &format!(
            "module library;\n{U8_GUARDS}{}{}",
            half("even", "odd"),
            half("odd", "even")
        ),
        "mutual recursion has none",
    );
}

#[test]
fn a_tree_recursion_is_bounded_in_depth() {
    let source = capped_sum("n - 1").replace("255 - 62", "255 - 10").replace(
        "return (n as i32) + rest",
        "let more = f(n - 1)?; return 1 + more + rest",
    );
    let checked = library(&source);
    assert_eq!(
        checked.invoke(2, &[10]).unwrap(),
        Outcome::Value(Some((1 << 10) - 1))
    );
}

/// An executable module: the closed run decides what it did, and a recursive
/// function it never invokes is admitted when it is measured.
#[test]
fn an_unreached_recursion_is_admitted_when_measured() {
    let program = |unreached: &str, main: &str| {
        format!(
            "#import std.fmt;\n#import std.io;\n{U8_GUARDS}\
fn f(n: u8) -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    let _c = capped(n)?;\n{unreached}    let r = f(n - 1)?;\n    return r;\n}}\n\
fn down(n: u8) -> i32 effects {{ throws<ArithmeticError> }} {{\n\
    match positive(n) {{\n\
        Result::Ok {{ value: _m }} => {{ let r = down(n - 1)?; return r + 1; }}\n\
        Result::Err {{ error: _e }} => {{ return 0; }}\n\
    }}\n}}\n\
fn main() -> i32 effects {{ io, throws<ArithmeticError> }} {{\n{main}    print dec v;\n    return 0;\n}}\n"
        )
    };
    let base = "    let _p = positive(n)?;\n";
    let run = "    let v = down(9)?;\n";
    // `down` is uncapped, so it has no measured depth; the run bounds it.
    let m = compile(&program(base, run)).expect("`f` is measured");
    assert_eq!(lines(&m), ["out: 9"]);
    let o = native_run(m.c_source.as_ref().unwrap(), "unreached");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "9\n");
    refuse(&program("", run), "the closed entry run never invokes it");
    refuse(&program("", run), NO_GUARD);
    // An unreached function may not lean on a recursion only the run bounds.
    refuse(
        &program(&format!("{base}    let _d = down(n)?;\n"), run),
        "its proved bound is 256 nested frames",
    );
    // Only what an unmeasured entry could reach is held to the static bound:
    // the run bounds `main`, whose untaken arm calls the 64-deep `f`, and an
    // unreached helper that never reaches `f` stays as the budget rule left it.
    let untaken = "    let w = down(9)?;\n    match positive(0) {\n        Result::Ok { value: _x } => { let r = f(3)?; return r + w; }\n        Result::Err { error: _e } => { return 0; }\n    }\n";
    let arm = program(base, untaken).replace("    print dec v;\n    return 0;\n", "");
    compile(&arm).expect("the run bounds `main`");
    let helper = "fn helper(n: u8) -> i32 effects { throws<ArithmeticError> } { let r = down(n)?; return r; }\n";
    compile(&(program(base, run) + helper)).expect("`helper` never reaches `f`");
    // A run that refuses is not rescued by a measure.
    refuse(
        &program(base, "    let v = down(64)?;\n"),
        "scalar call depth exceeded",
    );
}

// ------------------------------------------------ field writes (CONF-18)

const RECORDS: &str =
    "#import std.fmt;\n#import std.io;\ntype In { a: i32, b: u8 }\ntype P { x: i32, inner: In }\n";

/// `W48-QR-SCALAR-CALLS-FIELD-WRITE`: a field write of a record local, nested
/// paths included, under a row that declares (or infers) `mut`. The write is
/// the frame's own: the callee's copy is written, the caller's is not.
#[test]
fn a_field_write_under_mut_is_admitted_and_runs_natively() {
    let program = format!(
        "{RECORDS}\
fn bump(p: P) -> i32 effects {{ mut }} {{\n\
    p.x = p.x + 100;\n\
    p.inner.b = 7;\n\
    return p.x + (p.inner.b as i32);\n\
}}\n\
fn main() -> unit effects {{ io, mut }} {{\n\
    let p = P {{ x: 1, inner: In {{ a: 2, b: 3 }} }};\n\
    let r = bump(p);\n\
    print dec r;\n\
    let px = p.x;\n\
    print dec px;\n\
    p.inner.a = p.inner.a * 21;\n\
    let pa = p.inner.a;\n\
    print dec pa;\n\
    let pb = p.inner.b;\n\
    print dec pb;\n\
    return;\n\
}}\n"
    );
    let m = compile(&program).expect("a field write under `mut` is admitted");
    assert_eq!(m.execution_profile, SourceExecutionProfile::ScalarCallsV1);
    assert_eq!(lines(&m), ["out: 108", "out: 1", "out: 42", "out: 3"]);
    let CheckedSourceModule::ScalarCalls(checked) = &m.checked else {
        panic!("scalar-call checker result")
    };
    assert_eq!(
        checked.mut_functions().iter().copied().collect::<Vec<_>>(),
        [0, 1]
    );
    let o = native_run(m.c_source.as_ref().unwrap(), "write");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout), "108\n1\n42\n3\n");
    // With no row at all, `mut` is inferred, as `io` is.
    let inferred = program
        .replace("effects { mut } ", "")
        .replace("effects { io, mut } ", "");
    let m = compile(&inferred).expect("an absent row infers `mut`");
    assert_eq!(lines(&m), ["out: 108", "out: 1", "out: 42", "out: 3"]);
}

#[test]
fn field_write_boundaries_refuse() {
    let program = |body: &str, row: &str| {
        format!(
            "{RECORDS}fn other() -> i32 {{ return 1; }}\nfn main() -> unit effects {{ {row} }} {{\n    let p = P {{ x: 1, inner: In {{ a: 2, b: 3 }} }};\n{body}    let px = p.x;\n    print dec px;\n    return;\n}}\n"
        )
    };
    // An explicit row without `mut`; a callee's write reaches its caller.
    refuse(&program("    p.x = 2;\n", "io"), "derives `mut`");
    refuse(
        &format!(
            "{RECORDS}fn w() -> i32 effects {{ mut }} {{ let q = In {{ a: 1, b: 2 }}; q.a = 5; return q.a; }}\nfn main() -> unit effects {{ io }} {{ let v = w(); print dec v; return; }}\n"
        ),
        "derives `mut`",
    );
    // The value's type is the field's.
    refuse(
        &program("    p.inner.b = 300;\n", "io, mut"),
        "integer literal outside u8",
    );
    refuse(
        &program("    p.x = true;\n", "io, mut"),
        "expected i32 expression, found bool",
    );
    // A whole record field, a path that is not declared, a scalar local.
    refuse(
        &program("    p.inner = In { a: 0, b: 0 };\n", "io, mut"),
        "W48-QR-RECORD-FIELD-WHOLE-WRITE",
    );
    refuse(
        &program("    p.z = 1;\n", "io, mut"),
        "declares no field path `z`",
    );
    refuse(
        &program("    let n = 1;\n    n.x = 2;\n", "io, mut"),
        "names a record local",
    );
    // A checked fault in the written value refuses like any other.
    refuse(
        &program("    p.x = 2147483647 + 1;\n", "io, mut"),
        "i32 arithmetic overflow",
    );
    // A run-time fault in the written value, found by the closed run.
    refuse(
        &program("    p.x = p.x + 2147483647;\n", "io, mut"),
        "i32 arithmetic overflow",
    );
}

#[test]
fn the_mut_row_decision_matches_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../crates/qcore-core/tests/vectors/scalar_calls_field_write.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.ScalarCallsFieldWrite");
    let mut harness = file.harness();
    let rows = harness.assert_table(
        "mut_row_admitted",
        |row| {
            mut_row_admitted(
                row.bool("row_present"),
                row.bool("declares_mut"),
                row.bool("required"),
            )
        },
        |row| row.expected_bool(),
    );
    assert_eq!(rows.len(), 8);
    harness.finish();
}
