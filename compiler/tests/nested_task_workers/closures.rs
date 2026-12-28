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

//! Card `CONF-NESTED-WORKERS-CLOSURE-SPAWN`: a leaf closure spawned by a named
//! nested worker.
//!
//! A closure's capture list spells modes, not types, so its parameters are
//! decided at its spawn site from the places captured there. Each program here
//! is written twice, with closures and with hand-written workers declared where
//! the parser puts the hidden ones, and the two must emit the same C. The
//! closure's C then runs natively and is compared byte for byte with its own
//! reference run. A closure that spawns, and one whose site is never lowered,
//! stay refused.

use super::*;
use qcore_compiler::CheckedSourceModule;
use qcore_core::task_execution::check_task_module;
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_tasks::{
    lower_source_nested_tasks_for_target, lower_source_tasks, spawned_worker_may_spawn,
};

/// One program in two spellings. In `text`, `#W0` stands immediately before the
/// function that spawns closure 0 and `#S0` is that spawn's target.
struct Program {
    text: &'static str,
    /// The closure, the hand-written worker, and the call that names it.
    spawns: &'static [(&'static str, &'static str, &'static str)],
    buffers: usize,
    /// The reference's creation script when every nested creation fails.
    refused: &'static [bool],
}

impl Program {
    fn spell(&self, closures: bool) -> String {
        let mut text = self.text.to_owned();
        for (index, (closure, worker, call)) in self.spawns.iter().enumerate() {
            let (declaration, target) = if closures {
                ("", *closure)
            } else {
                (*worker, *call)
            };
            for (marker, replacement) in [("#W", declaration), ("#S", target)] {
                let marker = format!("{marker}{index}");
                assert_eq!(text.matches(&marker).count(), 1, "{marker}");
                text = text.replace(&marker, replacement);
            }
        }
        text
    }
}

/// Two nested workers capture a place of the same name and mode at different
/// types, and one of them captures what its first closure returned: each
/// parameter is its own site's.
const SITES: Program = Program {
    text: r#"
#W0
fn narrow(x: i32) -> i32 effects { spawn, join, may_block } {
    thread scope t {
        match spawn t #S0 {
            Result::Ok { value: h } => { let v = join move h?; return v; }
            Result::Err { error: refused } => { return x; }
        }
    }
}
#W1
#W2
fn wide(x: i64) -> i64 effects { throws<ArithmeticError>, spawn, join, may_block } {
    thread scope t {
        match spawn t #S1 {
            Result::Ok { value: h } => {
                let x8 = join move h?;
                match spawn t #S2 {
                    Result::Ok { value: g } => { let w = join move g?; let y = w as i64; return y; }
                    Result::Err { error: refused } => { return x; }
                }
            }
            Result::Err { error: refused } => { return x; }
        }
    }
}
fn main() -> i32 effects { throws<ArithmeticError>, throws<SpawnError>, spawn, join, may_block } {
    let x = 42;
    let big: i64 = 200;
    thread scope s {
        let a = spawn s narrow(copy x)?;
        let r = join move a?;
        let b = spawn s wide(copy big)?;
        let q = join move b?;
        return r;
    }
}
"#,
    spawns: &[
        (
            "|copy x| -> i32 { return x; }",
            "fn w0(x: i32) -> i32 { return x; }",
            "w0(copy x)",
        ),
        (
            "|copy x| -> u8 effects { throws<ArithmeticError> } { let y = x as u8; return y; }",
            "fn w1(x: i64) -> u8 effects { throws<ArithmeticError> } { let y = x as u8; return y; }",
            "w1(copy x)",
        ),
        (
            "|copy x8 as small, copy x| -> u8 { return small; }",
            "fn w2(small: u8, x: i64) -> u8 { return small; }",
            "w2(copy x8, copy x)",
        ),
    ],
    buffers: 0,
    refused: &[true, false, true, false],
};

/// A Buffer the entry moved into the worker moves on into a closure and back;
/// the worker's own Buffer is lent to one closure and leased in halves to two.
const BUFFERS: Program = Program {
    text: r#"
#W0
fn pass(b: own<Buffer<u64>> use one) -> own<Buffer<u64>> effects { spawn, join, may_block } {
    thread scope t {
        match spawn t #S0 {
            Result::Ok { value: h } => { let back = join move h?; return move back; }
            Result::Err { error: refused } => { return move b; }
        }
    }
}
#W1
#W2
#W3
fn lender(x: i64) -> i64 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let own = qcore_buffer_new(x)?;
    thread scope t {
        match spawn t #S1 {
            Result::Ok { value: r } => {
                let seen = join move r?;
                match spawn t #S2 {
                    Result::Ok { value: first } => {
                        match spawn t #S3 {
                            Result::Ok { value: second } => {
                                join move first;
                                join move second;
                                let after = qcore_buffer_read(own);
                                drop own;
                                return after;
                            }
                            Result::Err { error: e } => { join move first; drop own; return seen; }
                        }
                    }
                    Result::Err { error: e } => { drop own; return seen; }
                }
            }
            Result::Err { error: refused } => { drop own; return x; }
        }
    }
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let seed: u64 = 5;
    let start: i64 = -1;
    let b = qcore_buffer_new(seed)?;
    thread scope s {
        match spawn s pass(move b) {
            Result::Ok { value: h } => {
                let back = join move h?;
                let v = qcore_buffer_read(back);
                drop back;
                match spawn s lender(copy start) {
                    Result::Ok { value: k } => { let seen = join move k?; return 1; }
                    Result::Err { error: e } => { return 2; }
                }
            }
            Result::Err { error: refused } => { drop b; return 4; }
        }
    }
}
"#,
    spawns: &[
        (
            "|move b| -> own<Buffer<u64>> { let u = qcore_buffer_write(b, 18446744073709551615); return move b; }",
            "fn w0(b: own<Buffer<u64>> use one) -> own<Buffer<u64>> { let u = qcore_buffer_write(b, 18446744073709551615); return move b; }",
            "w0(move b)",
        ),
        (
            "|read own share FULL| -> i64 { let v = qcore_buffer_read(own); return v; }",
            "fn w1(own: borrow<Buffer<i64>>) -> i64 { let v = qcore_buffer_read(own); return v; }",
            "w1(read own share FULL)",
        ),
        (
            "|lend own 0..4| -> unit { let u = qcore_buffer_write(own, 0, 9); return; }",
            "fn w2(own: lend<Buffer<i64>>) -> unit { let u = qcore_buffer_write(own, 0, 9); return; }",
            "w2(lend own 0..4)",
        ),
        (
            "|lend own 4..8| -> unit { let u = qcore_buffer_write(own, 1, 7); return; }",
            "fn w3(own: lend<Buffer<i64>>) -> unit { let u = qcore_buffer_write(own, 1, 7); return; }",
            "w3(lend own 4..8)",
        ),
    ],
    buffers: 2,
    refused: &[true, false, true, false],
};

/// A record that owns a Buffer: a field is copied out of the worker's parameter
/// into one closure, then the whole record moves into another and back.
const RECORDS: Program = Program {
    text: r#"
type Job { count: i32, data: own<Buffer<u32>> }
#W0
#W1
fn outer(job: Job use one) -> Job effects { mut, spawn, join, may_block } {
    thread scope t {
        match spawn t #S0 {
            Result::Ok { value: h } => {
                let n = join move h?;
                match spawn t #S1 {
                    Result::Ok { value: g } => { let back = join move g?; return move back; }
                    Result::Err { error: refused } => { return move job; }
                }
            }
            Result::Err { error: refused } => { return move job; }
        }
    }
}
fn main() -> i32 effects { alloc, throws<AllocError>, spawn, join, may_block } {
    let start: u32 = 21;
    let data = qcore_buffer_new(start)?;
    let job = Job { count: 1, data: data };
    thread scope s {
        match spawn s outer(move job) {
            Result::Ok { value: h } => {
                let done = join move h?;
                let n = done.count;
                drop done;
                return n;
            }
            Result::Err { error: failure } => { drop job; return 1; }
        }
    }
}
"#,
    spawns: &[
        (
            "|copy job.count as n| -> i32 { return n; }",
            "fn w0(n: i32) -> i32 { return n; }",
            "w0(copy job.count)",
        ),
        (
            "|move job| -> Job effects { mut } { job.count = 41; return move job; }",
            "fn w1(job: Job use one) -> Job effects { mut } { job.count = 41; return move job; }",
            "w1(move job)",
        ),
    ],
    buffers: 1,
    refused: &[true, false],
};

/// Stack cells of a nested worker: one lent to two closures that run together,
/// then moved into a third, whose own frame holds it.
const CELLS: Program = Program {
    text: r#"
#W0
#W1
#W2
fn outer(x: i64) -> i64 effects { spawn, join, may_block } {
    let cell = qcore_stack_local(x);
    thread scope t {
        match spawn t #S0 {
            Result::Ok { value: a } => {
                match spawn t #S1 {
                    Result::Ok { value: b } => {
                        let one = join move a?;
                        let two = join move b?;
                        match spawn t #S2 {
                            Result::Ok { value: c } => { let v = join move c?; return v; }
                            Result::Err { error: e } => { return two; }
                        }
                    }
                    Result::Err { error: e } => { let one = join move a?; return one; }
                }
            }
            Result::Err { error: refused } => { let v = qcore_stack_read(cell); return v; }
        }
    }
}
fn main() -> i32 effects { throws<SpawnError>, throws<ArithmeticError>, spawn, join, may_block } {
    let x: i64 = -77;
    thread scope s { let h = spawn s outer(copy x)?; let r = join move h?; let n = r as i32; return n; }
}
"#,
    spawns: &[
        (
            "|read cell share 512| -> i64 { let v = qcore_stack_read(cell); return v; }",
            "fn w0(cell: borrow<stack<i64>>) -> i64 { let v = qcore_stack_read(cell); return v; }",
            "w0(read cell share 512)",
        ),
        (
            "|read cell share 512 as other| -> i64 { let v = qcore_stack_read(other); return v; }",
            "fn w1(other: borrow<stack<i64>>) -> i64 { let v = qcore_stack_read(other); return v; }",
            "w1(read cell share 512)",
        ),
        (
            "|move cell| -> i64 { let v = qcore_stack_read(cell); return v; }",
            "fn w2(cell: stack<i64> use one) -> i64 { let v = qcore_stack_read(cell); return v; }",
            "w2(move cell)",
        ),
    ],
    buffers: 0,
    refused: &[true, false],
};

/// A closure at the deepest admitted spawn whose arithmetic faults: the error
/// passes up through three named workers to the entry.
const DEEP_FAULT: Program = Program {
    text: r#"
#W0
fn w3(x: i64) -> i64 effects { throws<ArithmeticError>, spawn, join, may_block } {
    let step: i64 = 1;
    thread scope t { match spawn t #S0 { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return step; } } }
}
fn w2(x: i64) -> i64 effects { throws<ArithmeticError>, spawn, join, may_block } {
    thread scope t { match spawn t w3(copy x) { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return x; } } }
}
fn w1(x: i64) -> i64 effects { throws<ArithmeticError>, spawn, join, may_block } {
    thread scope t { match spawn t w2(copy x) { Result::Ok { value: h } => { let v = join move h?; return v; } Result::Err { error: e } => { return x; } } }
}
fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {
    let x: i64 = 9223372036854775807;
    thread scope s {
        let h = spawn s w1(copy x)?;
        match join move h {
            Result::Ok { value: v } => { return 0; }
            Result::Err { error: fault } => { return 7; }
        }
    }
}
"#,
    spawns: &[(
        "|copy x, copy step| -> i64 effects { throws<ArithmeticError> } { let z = x + step; return z; }",
        "fn w4(x: i64, step: i64) -> i64 effects { throws<ArithmeticError> } { let z = x + step; return z; }",
        "w4(copy x, copy step)",
    )],
    buffers: 0,
    refused: &[true, false],
};

const PROGRAMS: [(&str, &Program); 5] = [
    ("sites", &SITES),
    ("buffers", &BUFFERS),
    ("records", &RECORDS),
    ("cells", &CELLS),
    ("deep-fault", &DEEP_FAULT),
];

#[test]
fn a_nested_workers_closures_emit_what_their_hand_written_twins_do() {
    for (name, program) in PROGRAMS {
        let closures = compile(&program.spell(true));
        let twin = compile(&program.spell(false));
        assert_eq!(
            closures.execution_profile,
            SourceExecutionProfile::ScopedNestedTasksV1,
            "{name}"
        );
        assert_eq!(closures.execution_profile, twin.execution_profile, "{name}");
        assert!(closures.c_source.is_some(), "{name}");
        assert_eq!(closures.c_source, twin.c_source, "{name}: emitted C");
        for script in [&[][..], program.refused] {
            let run = render_task_observation(&reference(&closures, script.to_vec()));
            assert_eq!(
                run,
                render_task_observation(&reference(&twin, script.to_vec())),
                "{name}: reference run"
            );
            assert_eq!(
                run.matches("QCORE_BUFFER_ALLOC ").count(),
                program.buffers,
                "{name}: Buffers allocated"
            );
        }
    }
}

/// The parameters each hidden worker got, read back from the checked module.
#[test]
fn each_closures_captures_are_decided_at_its_own_site() {
    use qcore_core::scalar_types::ScalarType as FixedType;
    use qcore_core::task_execution::ScalarType;
    let module = compile(&SITES.spell(true));
    let CheckedSourceModule::ScopedTasks(checked) = &module.checked else {
        panic!("not a task module")
    };
    let parameters = |name: &str| -> Vec<ScalarType> {
        let function = checked
            .module()
            .functions
            .values()
            .find(|function| function.name == name)
            .unwrap_or_else(|| panic!("no `{name}`"));
        function.parameters.iter().map(|(_, ty)| *ty).collect()
    };
    let i64_ = ScalarType::Fixed(FixedType::I64);
    assert_eq!(parameters("narrow#closure1"), [ScalarType::I32]);
    assert_eq!(parameters("wide#closure1"), [i64_]);
    assert_eq!(
        parameters("wide#closure2"),
        [ScalarType::Fixed(FixedType::U8), i64_]
    );
}

/// A nested worker that spawns `spawn` and joins it, entered from `main`.
fn nested(parameters: &str, spawn: &str) -> String {
    source(&format!(
        "fn outer({parameters}) -> i32 effects {{ spawn, join, may_block }} {{
    thread scope t {{
        match spawn t {spawn} {{
            Result::Ok {{ value: h }} => {{ let v = join move h?; return v; }}
            Result::Err {{ error: refused }} => {{ return 0; }}
        }}
    }}
}}
fn main() -> i32 effects {{ throws<SpawnError>, spawn, join, may_block }} {{
    let x = 42;
    thread scope s {{ let h = spawn s outer(copy x)?; let r = join move h?; return r; }}
}}
"
    ))
}

const SPAWNING: &str = "|copy x| -> i32 effects { spawn, join, may_block } { thread scope u { \
    match spawn u |copy x| -> i32 { return x; } { Result::Ok { value: h } => { let v = join move h?; \
    return v; } Result::Err { error: e } => { return 0; } } } }";

/// The leaf closure is the control for each refusal below.
#[test]
fn a_leaf_closure_in_a_nested_worker_is_admitted() {
    let text = nested("x: i32", "|copy x| -> i32 { return x; }");
    let module = compile(text.strip_prefix(HEAD).unwrap());
    assert_eq!(
        reference(&module, vec![]).root_outcome,
        TaskOutcome::I32(42)
    );
}

#[test]
fn a_closure_that_spawns_stays_refused_inside_a_nested_worker() {
    const LEAF: &str = "spawned workers must be first-order leaf functions";
    assert_eq!(refused(&nested("x: i32", SPAWNING), LEAF), "Q600");
    // The same when what it spawns is a named worker.
    let named = SPAWNING.replace("|copy x| -> i32 { return x; } {", "inner(copy x) {");
    let text = nested("x: i32", &named).replace(
        "fn outer(",
        "fn inner(x: i32) -> i32 { return x; }\nfn outer(",
    );
    assert_eq!(refused(&text, LEAF), "Q600");
    // And in a worker nobody spawns: the rule does not depend on reaching it.
    let unreached = nested("x: i32", SPAWNING)
        .replace("spawn s outer(copy x)", "spawn s plain(copy x)")
        + "fn plain(x: i32) -> i32 { return x; }\n";
    assert_eq!(refused(&unreached, LEAF), "Q600");
}

/// No type is decided for a closure whose spawn is never lowered, and the module
/// is refused rather than lowered without it. The first refusal of the function
/// the spawn stands in is reported.
#[test]
fn a_closure_whose_site_is_never_lowered_is_refused() {
    let admitted = nested("x: i32", "|copy x| -> i32 { return x; }");
    // The spawn stands after the worker's return.
    let dead = admitted.replace(
        "    thread scope t {",
        "    return x;\n    thread scope t {",
    );
    assert_eq!(
        refused(&dead, "unreachable statements after return/raise"),
        "Q500"
    );
    // The worker is refused before its lowering reaches the spawn.
    let before = admitted.replace("    thread scope t {", "    drop x;\n    thread scope t {");
    assert_eq!(refused(&before, "drop requires an owned buffer"), "Q500");
    // The inner of two closures, whose outer one's own site is never lowered.
    let inner = nested("x: i32", SPAWNING).replace(
        "    thread scope t {",
        "    return x;\n    thread scope t {",
    );
    assert_eq!(
        refused(&inner, "unreachable statements after return/raise"),
        "Q500"
    );
}

/// A worker nobody spawns is lowered all the same, so its closure is decided,
/// and neither runs.
#[test]
fn a_closure_of_an_unreached_worker_is_decided_and_never_runs() {
    let text = nested("x: i32", "|copy x| -> i32 { return x; }")
        .replace("spawn s outer(copy x)", "spawn s plain(copy x)")
        + "fn plain(x: i32) -> i32 { return x; }\n";
    let module = compile(text.strip_prefix(HEAD).unwrap());
    assert_eq!(reference(&module, vec![]).tasks.len(), 2);
}

/// Only a worker has a loan, a lease or a cell borrow to capture. No mode hands
/// one on, and the closure is refused as its twin is: by the type check, which
/// asks before the transferability judgment does.
#[test]
fn a_workers_own_borrow_is_not_captured_in_any_mode() {
    for ty in ["borrow<Buffer>", "lend<Buffer>", "borrow<stack<i32>>"] {
        for capture in [
            "copy r",
            "move r",
            "read r share FULL",
            "lend r 0..1",
            "write r",
        ] {
            let closure = nested(
                &format!("r: {ty}"),
                &format!("|{capture}| -> i32 {{ return 1; }}"),
            );
            let twin = nested(&format!("r: {ty}"), &format!("w({capture})")).replace(
                "fn outer(",
                &format!("fn w(r: {ty}) -> i32 {{ return 1; }}\nfn outer("),
            );
            let first = |text: &str| {
                let errors = compile_files(
                    &[SourceFile::new("nested-tasks.qr", text)],
                    &CompileOptions::default(),
                )
                .unwrap_err();
                (errors[0].code.to_string(), errors[0].message.clone())
            };
            let found = first(&closure);
            assert_eq!(
                found,
                (
                    "Q020".to_owned(),
                    "capture type does not match worker parameter".to_owned()
                ),
                "{ty} {capture}"
            );
            assert_eq!(found, first(&twin), "{ty} {capture}");
        }
    }
}

/// The rules a nested worker's children obey do not ask how a child is spelled.
#[test]
fn a_closure_child_obeys_the_nested_workers_own_rules() {
    let leaf = "|copy x| -> i32 { return x; }";
    // Unjoined at the worker's return.
    let unjoined = nested("x: i32", leaf).replace("let v = join move h?; return v;", "return x;");
    assert_eq!(refused(&unjoined, "ScopeBusy("), "Q600");
    // A name of the worker's that the list does not capture.
    let uncaptured = nested("x: i32, y: i32", "|copy x| -> i32 { return y; }")
        .replace("outer(copy x)", "outer(copy x, copy x)");
    assert_eq!(
        refused(
            &uncaptured,
            "`y` belongs to the scope enclosing this closure"
        ),
        "Q013"
    );
    // The cell a closure still reads is not dropped under it.
    let cell = nested(
        "x: i32",
        "|read cell share FULL| -> i32 { let v = qcore_stack_read(cell); return v; }",
    )
    .replace(
        "    thread scope t {",
        "    let cell = qcore_stack_local(x);\n    thread scope t {",
    );
    compile(cell.strip_prefix(HEAD).unwrap());
    let dropped = cell.replace("let v = join move h?;", "drop cell; let v = join move h?;");
    assert_eq!(refused(&dropped, ""), "Q600");
}

/// A chain of workers in the Lean model's spelling, as a program: each worker
/// spawns the next, inline when the next is a closure.
fn chain(workers: &[&str]) -> String {
    let body = |target: Option<String>| match target {
        None => "{ return x; }".to_owned(),
        Some(target) => format!(
            "effects {{ spawn, join, may_block }} {{ thread scope t {{ match spawn t {target} {{ \
             Result::Ok {{ value: h }} => {{ let v = join move h?; return v; }} \
             Result::Err {{ error: e }} => {{ return 0; }} }} }} }}"
        ),
    };
    let mut declarations = String::new();
    let mut target = None;
    for (index, worker) in workers.iter().enumerate().rev() {
        let body = body(target);
        target = Some(if *worker == "named" {
            declarations.push_str(&format!("fn w{index}(x: i32) -> i32 {body}\n"));
            format!("w{index}(copy x)")
        } else {
            format!("|copy x| -> i32 {body}")
        });
    }
    source(&format!(
        "{declarations}fn main() -> i32 effects {{ throws<SpawnError>, spawn, join, may_block }} {{ \
         let x = 5; thread scope s {{ let h = spawn s {}?; let r = join move h?; return r; }} }}\n",
        target.unwrap()
    ))
}

/// The rule, and the route that applies it over every chain of at most four
/// workers, agree with the Lean model.
#[test]
fn closure_spawn_vectors_match_lean() {
    let file = decision_vectors::VectorFile::from_json(include_str!(
        "../../../crates/qcore-frontend/tests/vectors/nested_closure_spawn.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.NestedClosureSpawn");
    let mut harness = file.harness();
    let rule = harness.assert_table(
        "spawned_worker_may_spawn",
        |row| spawned_worker_may_spawn(row.bool("nested_route"), row.bool("closure")),
        |row| row.expected_bool(),
    );
    assert_eq!(rule.len(), 4);
    let chains = harness.assert_table(
        "chain_admitted",
        |row| {
            let text = chain(&row.str_list("workers"));
            let parsed = parse_source_program(&text).unwrap();
            let typed = elaborate_source(&parsed).unwrap();
            let lowered = if row.bool("nested_route") {
                lower_source_nested_tasks_for_target(&parsed, &typed, "main", None)
            } else {
                lower_source_tasks(&parsed, &typed, "main")
            };
            match lowered {
                Ok(module) => {
                    check_task_module(&module).unwrap();
                    true
                }
                Err(errors) => {
                    assert_eq!(errors[0].code, "Q600");
                    assert!(errors[0].message.contains("leaf functions"), "{errors:?}");
                    false
                }
            }
        },
        |row| row.expected_bool(),
    );
    assert_eq!(chains.len(), 60);
    harness.finish();
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
mod native_runs {
    use super::super::native::{
        BUILDS, NESTED_CREATE_FAILS, TRACK_BUFFER, balanced, matches, run_text, wide_sink,
    };
    use super::*;

    /// Every nested child starts late: its creation hook hands the thread a
    /// start routine that yields many times first. It changes the schedule,
    /// never the program.
    const CHILD_LATE: &str = r#"
#include <threads.h>
static int qcore_task_trampoline(void *);
static int qcore_late(void *record) {
    for (int turn = 0; turn < 2000; turn++) thrd_yield();
    return qcore_task_trampoline(record);
}
#define QCORE_TASK_CREATE(thread, start, record) \
    thrd_create((thread), (record)->identity > 255 ? qcore_late : (start), (record))
"#;

    #[test]
    fn nested_closures_match_their_reference_in_every_build() {
        for (name, program) in PROGRAMS {
            let module = compile(&program.spell(true));
            let text = wide_sink(&module);
            for flags in BUILDS {
                for prelude in ["", "", CHILD_LATE] {
                    let header = format!("{TRACK_BUFFER}\n{prelude}");
                    let output = run_text(&text, Some(&header), flags);
                    matches(&module, &output, vec![]);
                    balanced(&output, program.buffers);
                }
                // Every nested creation fails, so each capture is still the
                // worker's to use or drop.
                let header = format!("{TRACK_BUFFER}\n{NESTED_CREATE_FAILS}");
                let output = run_text(&text, Some(&header), flags);
                matches(&module, &output, program.refused.to_vec());
                balanced(&output, program.buffers);
            }
            println!("{name}: matched");
        }
    }

    /// One unforced schedule per program, no race reported.
    #[cfg(target_os = "linux")]
    #[test]
    fn nested_closures_run_clean_under_thread_sanitizer() {
        for (name, program) in PROGRAMS {
            let module = compile(&program.spell(true));
            let run =
                thread_sanitizer::run(&format!("nested-closure-{name}"), &wide_sink(&module), true)
                    .unwrap();
            assert!(run.clean, "{name}: {}", run.stderr);
            assert_eq!(
                run.stdout,
                render_task_observation(&reference(&module, vec![])),
                "{name}"
            );
        }
    }

    /// A lent cell is an address into the nested worker's frame.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_cell_lent_to_a_closure_is_clean_under_stack_use_after_return_detection() {
        use super::super::native::USE_AFTER_RETURN;
        use thread_sanitizer::PTHREAD_BINDING;
        let module = compile(&CELLS.spell(true));
        for _ in 0..5 {
            let output = run_text(&wide_sink(&module), Some(PTHREAD_BINDING), USE_AFTER_RETURN);
            matches(&module, &output, vec![]);
        }
    }
}
