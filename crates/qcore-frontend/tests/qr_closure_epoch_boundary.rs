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

//! Card `W48-QR-CLOSURE-EPOCH`: fail-closed boundary for closures on the epoch
//! routes (`source.epoch.bound.v1` and `source.epoch.tasks.v1`).
//!
//! Negative controls verify that:
//! 1. Spawning a closure on a pure `source.epoch.bound.v1` module is refused
//!    fail-closed (`Q600`) by `lower_source_epoch`.
//! 2. Spawning a closure with a scalar capture on a composed
//!    `source.epoch.tasks.v1` module is lifted to a hidden worker
//!    (`main#closure1`) that no epoch plan row can spell, and is refused
//!    fail-closed (`Q600`) by `lower_composed_epoch`.
//! 3. Spawning even a zero-capture closure (`||`) on a composed
//!    `source.epoch.tasks.v1` module is refused fail-closed (`Q600`) by
//!    `lower_composed_epoch`.
//! 4. Writing a closure spawn inside the `thread scope plan epoch { ... }`
//!    block itself is refused fail-closed (`Q600`) by `lower_composed_epoch`.
//!
//! Positive controls verify that:
//! 1. A pure `source.epoch.bound.v1` module with a named lexical worker
//!    (`thread scope reader { ... }`) and no closures lowers and checks
//!    cleanly under `check_flat_epoch`.
//! 2. A composed `source.epoch.tasks.v1` module with a named worker function
//!    matching its `thread scope worker { ... }` plan row and no closures
//!    splits, lowers, reconciles, and checks cleanly under `check_flat_epoch`.

use qcore_core::epoch_accounting::check_flat_epoch;
use qcore_core::task_execution::check_task_module;
use qcore_frontend::frontend::{elaborate_source, parse_source_program};
use qcore_frontend::source_epoch::{has_source_epoch, lower_source_epoch};
use qcore_frontend::source_epoch_tasks::{
    has_composed_epoch, lower_composed_epoch, split_composed_epoch,
};
use qcore_frontend::source_tasks::lower_source_tasks;

const SCALAR_EPOCH_EFFECTS: &str = "effects { throws<SpawnError>, spawn, join, may_block }";
const ALLOC_EPOCH_EFFECTS: &str =
    "effects { alloc, throws<AllocError>, throws<SpawnError>, spawn, join, may_block }";

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

#[test]
fn closure_spawn_refused_on_pure_epoch_route() {
    let source = "#import std.concurrency;\n\
                  fn main() -> unit effects { throws<SpawnError>, spawn, join, may_block } {\n\
                      let x = 42;\n\
                      thread scope e epoch {\n\
                          bound 65536 effort 1000;\n\
                          overhead scope 512 thread 128;\n\
                          let h = spawn e |copy x| -> i32 { return x; }?;\n\
                          let r = join move h?;\n\
                      }\n\
                  }\n";

    let parsed = parse_source_program(source).expect("parses");
    assert_eq!(parsed.closures().len(), 1, "one lifted closure");
    assert_eq!(parsed.closures()[0].hidden, "main#closure1");
    assert!(has_source_epoch(&parsed));
    assert!(!has_composed_epoch(&parsed));

    let typed = elaborate_source(&parsed).expect("elaborates");
    let err = lower_source_epoch(&parsed, &typed, "main")
        .expect_err("closure spawn must be refused fail-closed on `source.epoch.bound.v1`");
    assert_eq!(err[0].code, "Q600");
    assert!(
        err[0].message.contains("source.epoch.bound.v1"),
        "expected pure epoch route refusal, got: {}",
        err[0].message
    );
}

#[test]
fn closure_spawn_in_composed_epoch_refused_by_reconciliation() {
    let source = format!(
        "#import std.concurrency;\n\
         concurrency checked;\n\
         fn main() -> i32 {SCALAR_EPOCH_EFFECTS} {{\n\
             thread scope plan epoch {{\n\
                 bound 65536 effort 1000;\n\
                 overhead scope 512 thread 128;\n\
                 thread scope worker {{\n\
                     copy;\n\
                     peak 1024;\n\
                     effort 10;\n\
                     credit 4096 effort 100;\n\
                 }}\n\
             }}\n\
             let value = 42;\n\
             thread scope s {{\n\
                 let handle = spawn s |copy value| -> i32 {{ return value; }}?;\n\
                 let r = join move handle?;\n\
                 return r;\n\
             }}\n\
         }}\n"
    );

    let parsed = parse_source_program(&source).expect("parses");
    assert_eq!(parsed.closures().len(), 1, "one lifted closure");
    assert_eq!(parsed.closures()[0].hidden, "main#closure1");
    assert!(has_source_epoch(&parsed));
    assert!(has_composed_epoch(&parsed));

    let split = split_composed_epoch(&parsed, "main", None).expect("splits plan from task half");
    let task_parsed = parse_source_program(&split.task_source).expect("task half parses");
    let task_typed = elaborate_source(&task_parsed).expect("task half elaborates");
    let task_module =
        lower_source_tasks(&task_parsed, &task_typed, "main").expect("task half lowers");
    let checked = check_task_module(&task_module).expect("task half checks");

    let err = lower_composed_epoch(&parsed, "main", split.plan_span, &checked)
        .expect_err("lifted closure must be refused fail-closed by composed epoch reconciliation");
    assert_eq!(err[0].code, "Q600");
    assert!(
        err[0].message.contains("main#closure1"),
        "expected refusal naming hidden closure worker `main#closure1`, got: {}",
        err[0].message
    );
}

#[test]
fn zero_capture_closure_in_composed_epoch_refused_fail_closed() {
    let source = format!(
        "#import std.concurrency;\n\
         concurrency checked;\n\
         fn main() -> i32 {SCALAR_EPOCH_EFFECTS} {{\n\
             thread scope plan epoch {{\n\
                 bound 65536 effort 1000;\n\
                 overhead scope 512 thread 128;\n\
                 thread scope worker {{\n\
                     peak 1024;\n\
                     effort 10;\n\
                     credit 4096 effort 100;\n\
                 }}\n\
             }}\n\
             thread scope s {{\n\
                 let handle = spawn s || -> i32 {{ return 7; }}?;\n\
                 let r = join move handle?;\n\
                 return r;\n\
             }}\n\
         }}\n"
    );

    let parsed = parse_source_program(&source).expect("parses");
    assert_eq!(parsed.closures().len(), 1, "zero-capture closure is lifted");
    assert_eq!(parsed.closures()[0].hidden, "main#closure1");
    assert!(has_composed_epoch(&parsed));

    let split = split_composed_epoch(&parsed, "main", None).expect("splits plan from task half");
    let task_parsed = parse_source_program(&split.task_source).expect("task half parses");
    let task_typed = elaborate_source(&task_parsed).expect("task half elaborates");
    let task_module =
        lower_source_tasks(&task_parsed, &task_typed, "main").expect("task half lowers");
    let checked = check_task_module(&task_module).expect("task half checks");

    let err = lower_composed_epoch(&parsed, "main", split.plan_span, &checked)
        .expect_err("zero-capture closure must be refused fail-closed on composed epoch route");
    assert_eq!(err[0].code, "Q600");
    assert!(
        err[0].message.contains("main#closure1"),
        "expected refusal naming hidden closure worker `main#closure1`, got: {}",
        err[0].message
    );
}

#[test]
fn closure_spawn_inside_epoch_plan_refused_fail_closed() {
    let source = format!(
        "#import std.concurrency;\n\
         concurrency checked;\n\
         fn worker(x: i32) -> i32 {{ return x; }}\n\
         fn main() -> i32 {SCALAR_EPOCH_EFFECTS} {{\n\
             thread scope plan epoch {{\n\
                 bound 65536 effort 1000;\n\
                 overhead scope 512 thread 128;\n\
                 let stray = spawn plan || -> i32 {{ return 1; }}?;\n\
                 thread scope worker {{\n\
                     copy;\n\
                     peak 1024;\n\
                     effort 10;\n\
                     credit 4096 effort 100;\n\
                 }}\n\
             }}\n\
             let value = 42;\n\
             thread scope s {{\n\
                 let handle = spawn s worker(copy value)?;\n\
                 let r = join move handle?;\n\
                 return r;\n\
             }}\n\
         }}\n"
    );

    let parsed = parse_source_program(&source).expect("parses");
    assert_eq!(parsed.closures().len(), 1, "closure inside plan is lifted");
    assert!(has_composed_epoch(&parsed));

    let split = split_composed_epoch(&parsed, "main", None).expect("splits plan from task half");
    let task_parsed = parse_source_program(&split.task_source).expect("task half parses");
    let task_typed = elaborate_source(&task_parsed).expect("task half elaborates");
    let task_module =
        lower_source_tasks(&task_parsed, &task_typed, "main").expect("task half lowers");
    let checked = check_task_module(&task_module).expect("task half checks");

    let err = lower_composed_epoch(&parsed, "main", split.plan_span, &checked)
        .expect_err("closure spawn inside epoch plan must be refused fail-closed");
    assert_eq!(err[0].code, "Q600");
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

#[test]
fn named_lexical_worker_admitted_on_pure_epoch_route() {
    let source = "#import std.concurrency;\n\
                  fn main() -> unit {\n\
                      thread scope e epoch {\n\
                          let page = share 4096;\n\
                          bound 65536 effort 1000;\n\
                          overhead scope 512 thread 128;\n\
                          thread scope reader {\n\
                              read page;\n\
                              peak 3072;\n\
                              effort 10;\n\
                              credit 8192 effort 100;\n\
                              retained 256;\n\
                              join(move);\n\
                          }\n\
                      }\n\
                  }\n";

    let parsed = parse_source_program(source).expect("parses");
    assert!(parsed.closures().is_empty(), "lexical worker, no closure");
    assert!(has_source_epoch(&parsed));
    assert!(!has_composed_epoch(&parsed));

    let typed = elaborate_source(&parsed).expect("elaborates");
    let lowered = lower_source_epoch(&parsed, &typed, "main")
        .expect("named lexical worker on `source.epoch.bound.v1` must lower");
    assert_eq!(lowered.program.declared_task_count, 1);
    check_flat_epoch(&lowered.program)
        .expect("lowered pure epoch module must pass `check_flat_epoch`");
}

#[test]
fn named_worker_admitted_on_composed_epoch_route() {
    let source = format!(
        "#import std.concurrency;\n\
         concurrency checked;\n\
         fn worker(buffer: own<Buffer> use one) -> own<Buffer> {{ return move buffer; }}\n\
         fn main() -> i32 {ALLOC_EPOCH_EFFECTS} {{\n\
             thread scope plan epoch {{\n\
                 bound 65536 effort 1000;\n\
                 overhead scope 512 thread 128;\n\
                 thread scope worker {{\n\
                     move;\n\
                     peak 1024;\n\
                     effort 10;\n\
                     credit 4096 effort 100;\n\
                     retained 64;\n\
                     join(drop);\n\
                 }}\n\
             }}\n\
             let buffer = qcore_buffer_new(42)?;\n\
             thread scope s {{\n\
                 match spawn s worker(move buffer) {{\n\
                     Result::Ok {{ value: handle }} => {{\n\
                         let returned = join move handle?;\n\
                         let value = qcore_buffer_read(returned);\n\
                         drop returned;\n\
                         return value;\n\
                     }}\n\
                     Result::Err {{ error: failure }} => {{\n\
                         let value = qcore_buffer_read(buffer);\n\
                         drop buffer;\n\
                         return value;\n\
                     }}\n\
                 }}\n\
             }}\n\
         }}\n"
    );

    let parsed = parse_source_program(&source).expect("parses");
    assert!(parsed.closures().is_empty(), "named worker, no closure");
    assert!(has_source_epoch(&parsed));
    assert!(has_composed_epoch(&parsed));

    let split = split_composed_epoch(&parsed, "main", None).expect("splits plan from task half");
    let task_parsed = parse_source_program(&split.task_source).expect("task half parses");
    let task_typed = elaborate_source(&task_parsed).expect("task half elaborates");
    let task_module =
        lower_source_tasks(&task_parsed, &task_typed, "main").expect("task half lowers");
    let checked = check_task_module(&task_module).expect("task half checks");

    let lowered = lower_composed_epoch(&parsed, "main", split.plan_span, &checked)
        .expect("named worker on `source.epoch.tasks.v1` must reconcile and lower");
    assert_eq!(lowered.rows.len(), 1);
    assert_eq!(lowered.rows[0].worker, "worker");
    check_flat_epoch(&lowered.plan.program)
        .expect("lowered composed epoch module must pass `check_flat_epoch`");
}
