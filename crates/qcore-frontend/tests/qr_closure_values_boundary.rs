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

//! Card `W48-QR-CLOSURE-VALUES`: fail-closed conformance boundary for `.qr`
//! closures as values vs. direct `spawn SCOPE` targets.
//!
//! Negative controls verify that storing a closure in a `let` binding, passing
//! a closure as a named-worker or ordinary function call argument, returning a
//! closure, calling a closure directly, or parenthesizing a closure after
//! `spawn SCOPE` is rejected fail-closed (`Q038` / parse-time `Q000`) and
//! never lifted into `SourceProgram::closures()`.
//!
//! Positive controls verify that closures used directly as `spawn SCOPE`
//! targets (with `copy` scalar capture, empty `||` capture list, or `move`
//! owned-buffer capture) are lifted, pass operator and import gates, elaborate,
//! lower to task IR, and pass `check_task_module`.

use qcore_core::task_execution::check_task_module;
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::module_imports::check_source_imports;
use qcore_frontend::pipe::check_source_operators;
use qcore_frontend::source_tasks::lower_source_tasks;

const HEAD: &str = "#import std.concurrency;\nconcurrency checked;\n";
const EFFECTS: &str = "effects { throws<SpawnError>, spawn, join, may_block }";
const OWNER_EFFECTS: &str =
    "effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block }";

fn task_module(body: &str) -> String {
    format!("{HEAD}fn main() -> i32 {EFFECTS} {{\n    let x: i32 = 42;\n    {body}\n}}\n")
}

fn assert_operator_refused_closure_value(source: &str) {
    let parsed = parse_source_program(source)
        .unwrap_or_else(|err| panic!("expected parse to defer to operator gate, got {err}"));
    assert!(
        parsed.closures().is_empty(),
        "closure in value position must never be lifted: {:?}",
        parsed.closures()
    );
    let operator_errors = check_source_operators(&parsed)
        .expect_err("expected check_source_operators to refuse closure-as-value");
    assert!(
        operator_errors.iter().any(|diag| {
            diag.code == "Q038"
                && diag.message.contains("a closure is a spawn target only")
                && diag.message.contains("W48-QR-CLOSURE-VALUES")
        }),
        "expected Q038 mentioning W48-QR-CLOSURE-VALUES, got {operator_errors:#?}"
    );
    let import_errors = check_source_imports(&parsed)
        .expect_err("expected check_source_imports to propagate Q038 refusal");
    assert!(
        import_errors.iter().any(|diag| diag.code == "Q038"),
        "expected Q038 from check_source_imports, got {import_errors:#?}"
    );
}

fn assert_parse_refused(source: &str, expected_needle: &str) {
    let err = parse_source_program(source)
        .expect_err("expected parse_source_program to refuse closure-as-value");
    let message = err.to_string();
    assert!(
        message.contains(expected_needle),
        "expected parse error mentioning `{expected_needle}`, got `{message}`"
    );
}

fn assert_spawn_closure_admitted(source: &str, expected_hidden: &str) {
    let parsed = parse_source_program(source)
        .unwrap_or_else(|err| panic!("expected valid closure spawn to parse, got {err}"));
    assert_eq!(parsed.closures().len(), 1);
    assert_eq!(parsed.closures()[0].hidden, expected_hidden);
    check_source_operators(&parsed)
        .unwrap_or_else(|errs| panic!("expected operator gate to admit spawn closure: {errs:#?}"));
    check_source_imports(&parsed)
        .unwrap_or_else(|errs| panic!("expected import gate to admit spawn closure: {errs:#?}"));
    let typed = elaborate_source(&parsed)
        .unwrap_or_else(|errs| panic!("expected elaboration to admit spawn closure: {errs:#?}"));
    let module = lower_source_tasks(&parsed, &typed, "main")
        .unwrap_or_else(|errs| panic!("expected task lowering to admit spawn closure: {errs:#?}"));
    check_task_module(&module)
        .unwrap_or_else(|err| panic!("expected check_task_module to admit spawn closure: {err:?}"));
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: closure-as-value positions
// ---------------------------------------------------------------------------

#[test]
fn closure_stored_in_let_binding_is_refused_fail_closed() {
    assert_operator_refused_closure_value(&task_module(
        "let c = |copy x| -> i32 { return x; };\n    return 0;",
    ));
    assert_operator_refused_closure_value(&task_module(
        "let c = || -> i32 { return 1; };\n    return 0;",
    ));
    assert_operator_refused_closure_value(&task_module(
        "let c = |copy x| -> i32 effects { } { return x; };\n    return 0;",
    ));
}

#[test]
fn closure_passed_to_named_worker_is_refused_fail_closed() {
    let with_worker = |spawn: &str| {
        format!(
            "{HEAD}fn worker(a: i32) -> i32 {{ return a; }}\n\
             fn main() -> i32 {EFFECTS} {{\n    let x: i32 = 42;\n    let y: i32 = 7;\n    \
             thread scope s {{\n        let h = {spawn}?;\n        let r = join move h?;\n        \
             return r;\n    }}\n}}\n"
        )
    };
    assert_parse_refused(
        &with_worker("spawn s worker(|copy x| -> i32 { return x; })"),
        "W48-QR-CLOSURE-VALUES",
    );
    assert_parse_refused(
        &with_worker("spawn s worker(|| -> i32 { return 1; })"),
        "W48-QR-CLOSURE-VALUES",
    );
    assert_parse_refused(
        &with_worker("spawn s worker(copy x, |copy y| -> i32 { return y; })"),
        "W48-QR-CLOSURE-VALUES",
    );
}

#[test]
fn closure_passed_as_function_argument_is_refused_fail_closed() {
    let with_helper = |call: &str| {
        format!(
            "{HEAD}fn take(v: i32) -> i32 {{ return v; }}\n\
             fn main() -> i32 {EFFECTS} {{\n    let x: i32 = 42;\n    {call}\n}}\n"
        )
    };
    assert_operator_refused_closure_value(&with_helper(
        "let r = take(|copy x| -> i32 { return x; });\n    return r;",
    ));
    assert_operator_refused_closure_value(&with_helper(
        "let r = take(|| -> i32 { return 1; });\n    return r;",
    ));
}

#[test]
fn closure_returned_as_value_is_refused_fail_closed() {
    assert_operator_refused_closure_value(&task_module(
        "return |copy x| -> i32 { return x; };",
    ));
    assert_operator_refused_closure_value(&task_module(
        "return || -> i32 { return 1; };",
    ));
}

#[test]
fn closure_called_directly_is_refused_fail_closed() {
    assert_operator_refused_closure_value(&task_module(
        "let r = (|copy x| -> i32 { return x; })();\n    return r;",
    ));
    assert_operator_refused_closure_value(&task_module(
        "let r = (|| -> i32 { return 1; })();\n    return r;",
    ));
    assert_operator_refused_closure_value(&task_module(
        "|copy x| -> i32 { return x; }();\n    return 0;",
    ));
    assert_operator_refused_closure_value(&task_module(
        "|| -> i32 { return 1; }();\n    return 0;",
    ));
}

#[test]
fn parenthesized_closure_after_spawn_is_refused_fail_closed() {
    let source = task_module(
        "thread scope s {\n        let h = spawn s (|copy x| -> i32 { return x; })?;\n        \
         let r = join move h?;\n        return r;\n    }",
    );
    assert_parse_refused(&source, "expected");
}

// ---------------------------------------------------------------------------
// Positive controls: direct `spawn SCOPE` target closures
// ---------------------------------------------------------------------------

#[test]
fn closure_as_direct_spawn_target_with_copy_capture_is_admitted() {
    let source = task_module(
        "thread scope s {\n        let h = spawn s |copy x| -> i32 { return x; }?;\n        \
         let r = join move h?;\n        return r;\n    }",
    );
    assert_spawn_closure_admitted(&source, "main#closure1");
}

#[test]
fn closure_as_direct_spawn_target_with_empty_captures_is_admitted() {
    let source = task_module(
        "thread scope s {\n        let h = spawn s || -> i32 { return 42; }?;\n        \
         let r = join move h?;\n        return r;\n    }",
    );
    assert_spawn_closure_admitted(&source, "main#closure1");
}

#[test]
fn closure_as_direct_spawn_target_with_move_buffer_is_admitted() {
    let source = format!(
        "{HEAD}fn main() -> i32 {OWNER_EFFECTS} {{\n    let p = qcore_buffer_new(1)?;\n    \
         thread scope s {{\n        match spawn s |move p| -> i32 {{ drop p; return 7; }} {{\n            \
         Result::Ok {{ value: h }} => {{ let r = join move h?; return r; }}\n            \
         Result::Err {{ error: f }} => {{ drop p; return 1; }}\n        }}\n    }}\n}}\n"
    );
    assert_spawn_closure_admitted(&source, "main#closure1");
}
