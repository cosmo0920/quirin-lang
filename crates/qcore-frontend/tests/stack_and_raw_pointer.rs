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

//! Card `PR2-LANG` (CT44, CT47): frontend and task-ledger tests for
//! stack-capturable locals (`stack<T>`, `borrow<stack<T>>`) and raw pointers
//! (`ptr<const, T>`, `ptr<mut, T>`), with positive and negative controls for
//! every diagnostic and capture mode.

use qcore_core::task_execution::check_task_module;
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_tasks::lower_source_tasks;

fn task_diagnostic(source: &str) -> Option<(String, String)> {
    let parsed = match parse_source_program(source) {
        Ok(parsed) => parsed,
        Err(error) => return Some(("Q000".to_string(), error.message)),
    };
    let typed = match elaborate_source(&parsed) {
        Ok(typed) => typed,
        Err(errors) => {
            let first = errors.first().expect("elaboration rejection");
            return Some((first.code.to_string(), first.message.clone()));
        }
    };
    match lower_source_tasks(&parsed, &typed, "main") {
        Ok(module) => match check_task_module(&module) {
            Ok(_) => None,
            Err(errors) => {
                let first = errors.first().expect("checker rejection");
                Some(("Q600".to_string(), first.message.clone()))
            }
        },
        Err(errors) => {
            let first = errors.first().expect("lowering rejection");
            Some((first.code.to_string(), first.message.clone()))
        }
    }
}

#[test]
fn stack_local_borrow_joined_before_frame_exit_is_admitted() {
    let source = r#"
#import std.concurrency;
concurrency checked;

fn reader(payload: borrow<stack<i32>>) -> i32 {
    let seen = qcore_stack_read(payload);
    return seen;
}

fn main() -> i32 effects { spawn, join, may_block } {
    let local = qcore_stack_local(7);
    thread scope s {
        match spawn s reader(read local share FULL) {
            Result::Ok { value: handle } => {
                let parent_seen = qcore_stack_read(local);
                let child_seen = join move handle?;
                return child_seen;
            }
            Result::Err { error: failure } => {
                return 1;
            }
        }
    }
}
"#;
    assert_eq!(task_diagnostic(source), None);
}

#[test]
fn stack_local_frame_exit_before_join_is_refused() {
    let source = r#"
#import std.concurrency;
concurrency checked;

fn reader(payload: borrow<stack<i32>>) -> i32 {
    let seen = qcore_stack_read(payload);
    return seen;
}

fn main() -> i32 effects { spawn, join, may_block } {
    let local = qcore_stack_local(7);
    thread scope s {
        match spawn s reader(read local share FULL) {
            Result::Ok { value: handle } => {
                return 0;
            }
            Result::Err { error: failure } => {
                return 1;
            }
        }
    }
}
"#;
    let (code, message) = task_diagnostic(source).expect("frame exit before join must refuse");
    assert_eq!(code, "Q600");
    assert!(
        message.contains("ScopeBusy") && message.contains("cleanup preempted"),
        "unexpected diagnostic: {message}"
    );
}

#[test]
fn stack_local_environment_move_before_join_is_refused() {
    let source = r#"
#import std.concurrency;
concurrency checked;

fn reader(payload: borrow<stack<i32>>) -> i32 {
    let seen = qcore_stack_read(payload);
    return seen;
}

fn consumer(payload: stack<i32> use one) -> i32 {
    let seen = qcore_stack_read(payload);
    return seen;
}

fn main() -> i32 effects { spawn, join, may_block } {
    let local = qcore_stack_local(7);
    thread scope s {
        match spawn s reader(read local share FULL) {
            Result::Ok { value: h1 } => {
                match spawn s consumer(move local) {
                    Result::Ok { value: h2 } => {
                        let a = join move h1?;
                        let b = join move h2?;
                        return a;
                    }
                    Result::Err { error: e2 } => {
                        let a = join move h1?;
                        return a;
                    }
                }
            }
            Result::Err { error: e1 } => {
                return 1;
            }
        }
    }
}
"#;
    let (code, message) = task_diagnostic(source).expect("move before join must refuse");
    assert_eq!(code, "Q600");
    assert!(
        message.contains("LoanOutstanding"),
        "unexpected diagnostic: {message}"
    );
}

#[test]
fn stack_local_move_after_join_is_admitted() {
    let source = r#"
#import std.concurrency;
concurrency checked;

fn reader(payload: borrow<stack<i32>>) -> i32 {
    let seen = qcore_stack_read(payload);
    return seen;
}

fn consumer(payload: stack<i32> use one) -> i32 {
    let seen = qcore_stack_read(payload);
    return seen;
}

fn main() -> i32 effects { spawn, join, may_block } {
    let local = qcore_stack_local(7);
    thread scope s {
        match spawn s reader(read local share FULL) {
            Result::Ok { value: h1 } => {
                let a = join move h1?;
                match spawn s consumer(move local) {
                    Result::Ok { value: h2 } => {
                        let b = join move h2?;
                        return b;
                    }
                    Result::Err { error: e2 } => {
                        return a;
                    }
                }
            }
            Result::Err { error: e1 } => {
                return 1;
            }
        }
    }
}
"#;
    assert_eq!(task_diagnostic(source), None);
}

#[test]
fn stack_local_drop_before_join_is_refused() {
    let source = r#"
#import std.concurrency;
concurrency checked;

fn reader(payload: borrow<stack<i32>>) -> i32 {
    let seen = qcore_stack_read(payload);
    return seen;
}

fn main() -> i32 effects { spawn, join, may_block } {
    let local = qcore_stack_local(7);
    thread scope s {
        match spawn s reader(read local share FULL) {
            Result::Ok { value: handle } => {
                drop local;
                let seen = join move handle?;
                return seen;
            }
            Result::Err { error: failure } => {
                return 1;
            }
        }
    }
}
"#;
    let (code, message) = task_diagnostic(source).expect("drop before join must refuse");
    assert_eq!(code, "Q600");
    assert!(
        message.contains("LoanOutstanding"),
        "unexpected diagnostic: {message}"
    );
}

#[test]
fn stack_local_and_borrow_cannot_return_from_worker() {
    let return_stack = r#"
#import std.concurrency;
concurrency checked;

fn bad() -> stack<i32> {
    let local = qcore_stack_local(1);
    return local;
}

fn main() -> i32 {
    return 0;
}
"#;
    let (code, _) = task_diagnostic(return_stack).expect("returning stack<i32> must refuse");
    assert_eq!(code, "Q020");

    let return_borrow = r#"
#import std.concurrency;
concurrency checked;

fn bad(p: borrow<stack<i32>>) -> borrow<stack<i32>> {
    return p;
}

fn main() -> i32 {
    return 0;
}
"#;
    let (code, _) =
        task_diagnostic(return_borrow).expect("returning borrow<stack<i32>> must refuse");
    assert_eq!(code, "Q020");
}

#[test]
fn raw_pointer_is_locally_copy_within_one_thread() {
    let source = r#"
#import std.concurrency;
concurrency checked;

fn main() -> i32 {
    let local = qcore_stack_local(7);
    let p: ptr<const, i32> = qcore_raw_ptr(local);
    let q: ptr<const, i32> = p;
    let r = q;
    return 0;
}
"#;
    assert_eq!(task_diagnostic(source), None);
}

#[test]
fn raw_pointer_mut_from_immutable_refuses_at_q020() {
    let source = r#"
#import std.concurrency;
concurrency checked;

fn main() -> i32 {
    let x = 7;
    let p: ptr<mut, i32> = qcore_raw_ptr(x);
    return 0;
}
"#;
    let (code, message) =
        task_diagnostic(source).expect("ptr<mut, i32> from immutable scalar must refuse");
    assert_eq!(code, "Q020");
    assert!(
        message.contains("ptr<mut"),
        "unexpected diagnostic: {message}"
    );
}

#[test]
fn raw_pointer_is_refused_across_spawn_in_every_capture_mode() {
    for (capture, expected_code, expected_fragment) in [
        (
            "copy p",
            "Q600",
            "carries no declared cross-thread transfer or share contract",
        ),
        (
            "move p",
            "Q600",
            "carries no declared cross-thread transfer or share contract",
        ),
        (
            "read p share FULL",
            "Q600",
            "carries no declared cross-thread transfer or share contract",
        ),
        (
            "lend p 0..4",
            "Q600",
            "carries no declared cross-thread transfer or share contract",
        ),
        (
            "write p",
            "Q600",
            "no kind crosses a spawn boundary under it",
        ),
        ("p", "Q000", "capture requires"),
    ] {
        let source = format!(
            r#"
#import std.concurrency;
concurrency checked;

fn reader(raw: ptr<const, i32>) -> i32 {{
    return 0;
}}

fn main() -> i32 effects {{ spawn, join, may_block }} {{
    let local = qcore_stack_local(7);
    let p: ptr<const, i32> = qcore_raw_ptr(local);
    let q = p;
    thread scope s {{
        match spawn s reader({capture}) {{
            Result::Ok {{ value: handle }} => {{
                let seen = join move handle?;
                return seen;
            }}
            Result::Err {{ error: failure }} => {{
                return 1;
            }}
        }}
    }}
}}
"#
        );
        let (code, message) =
            task_diagnostic(&source).unwrap_or_else(|| panic!("capture `{capture}` must refuse"));
        assert_eq!(code, expected_code, "capture `{capture}`: {message}");
        assert!(
            message.contains(expected_fragment),
            "capture `{capture}` unexpected message: {message}"
        );
    }
}
