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

//! Card `W48-QR-F02-TYPED-PAYLOADS`: the F02 observable alphabet carries typed
//! `Buffer<T>` payload events (`TypedAllocated`, `TypedRead`, `TypedWritten`)
//! for all §G02t integer/bool types and `f32`/`f64` (with canonical NaN),
//! while keeping every `i32` event, digest, and CT proof-leg byte-for-byte
//! unchanged.

#[cfg(unix)]
#[path = "../../tests/support/diagnostic_sink.rs"]
mod diagnostic_sink;

use qcore_compiler::scalar_types::{PointerWidth, RecordedTarget, ScalarType};
use qcore_compiler::{CompileOptions, CompiledModule, SourceFile, compile_files_for_target};
use qcore_core::prelude::concurrency::task_execution::{
    TaskExecutionScript, execute_task_module, render_task_observation,
};
use qcore_core::scalar_floats;
use qcore_core::task_trace_relation::{
    AdmittedCausalOrder, ObservedEvent, TraceRelationViolation, parse_observed_trace,
    reference_trace, relate,
};

const TASKS: &str = "#import std.concurrency;\nconcurrency checked;\n";
const ENTRY: &str = "alloc, throws<AllocError>, spawn, join, may_block";

fn host_target() -> RecordedTarget {
    RecordedTarget {
        pointer_width: if cfg!(target_pointer_width = "64") {
            PointerWidth::W64
        } else {
            PointerWidth::W32
        },
        triple: if cfg!(target_os = "macos") {
            format!("{}-apple-darwin", std::env::consts::ARCH)
        } else {
            "x86_64-unknown-linux-gnu".into()
        },
        compiler: "the host C compiler".into(),
    }
}

fn admitted(source: &str) -> CompiledModule {
    compile_files_for_target(
        &[SourceFile::new("f02_typed_payloads.qr", source)],
        &CompileOptions::default(),
        Some(&host_target()),
    )
    .unwrap_or_else(|e| panic!("refused: {e:?}\n{source}"))
}

fn typed_round_trip_program(ty: ScalarType, init_expr: &str, next_expr: &str) -> String {
    format!(
        "{TASKS}\
fn worker(b: own<Buffer<{ty}>> use one, next: {ty}) -> own<Buffer<{ty}>> {{
    let before = qcore_buffer_read(b);
    let wrote = qcore_buffer_write(b, next);
    return move b;
}}
fn main() -> i32 effects {{ {ENTRY} }} {{
{init_expr}\
{next_expr}\
    let b = qcore_buffer_new(v)?;
    thread scope s {{
        match spawn s worker(move b, copy w) {{
            Result::Ok {{ value: h }} => {{
                let r = join move h?;
                let after = qcore_buffer_read(r);
                drop r;
                return 0;
            }}
            Result::Err {{ error: f }} => {{
                drop b;
                return 1;
            }}
        }}
    }}
}}
"
    )
}

fn typed_loan_program(ty: ScalarType, init_expr: &str) -> String {
    format!(
        "{TASKS}\
fn reader(b: borrow<Buffer<{ty}>>) -> i32 {{
    let seen = qcore_buffer_read(b);
    return 0;
}}
fn main() -> i32 effects {{ {ENTRY} }} {{
{init_expr}\
    let b = qcore_buffer_new(v)?;
    thread scope s {{
        match spawn s reader(read b share FULL) {{
            Result::Ok {{ value: h }} => {{
                let a = join move h?;
                let after = qcore_buffer_read(b);
                drop b;
                return a;
            }}
            Result::Err {{ error: f }} => {{
                drop b;
                return 1;
            }}
        }}
    }}
}}
"
    )
}

struct TypedCase {
    label: &'static str,
    ty: ScalarType,
    init_expr: &'static str,
    next_expr: &'static str,
    expected_init: i128,
    expected_next: i128,
    /// Read by the native run only, which needs a Unix host.
    #[cfg_attr(not(unix), allow(dead_code))]
    is_float: bool,
}

fn cases() -> Vec<TypedCase> {
    vec![
        TypedCase {
            label: "u8",
            ty: ScalarType::U8,
            init_expr: "    let v: u8 = 7;\n",
            next_expr: "    let w: u8 = 255;\n",
            expected_init: 7,
            expected_next: 255,
            is_float: false,
        },
        TypedCase {
            label: "i64",
            ty: ScalarType::I64,
            init_expr: "    let v: i64 = -42;\n",
            next_expr: "    let w: i64 = 9000000000000;\n",
            expected_init: -42,
            expected_next: 9_000_000_000_000,
            is_float: false,
        },
        TypedCase {
            label: "bool",
            ty: ScalarType::Bool,
            init_expr: "    let v: bool = false;\n",
            next_expr: "    let w: bool = true;\n",
            expected_init: 0,
            expected_next: 1,
            is_float: false,
        },
        TypedCase {
            label: "f32_finite",
            ty: ScalarType::F32,
            init_expr: "    let v: f32 = 1.5;\n",
            next_expr: "    let w: f32 = -2.25;\n",
            expected_init: i128::from(1.5f32.to_bits()),
            expected_next: i128::from((-2.25f32).to_bits()),
            is_float: true,
        },
        TypedCase {
            label: "f32_nan",
            ty: ScalarType::F32,
            init_expr: "    let vz: f32 = 0.0;\n    let v = vz / vz;\n",
            next_expr: "    let wz: f32 = 0.0;\n    let wp = wz / wz;\n    let w = -wp;\n",
            expected_init: scalar_floats::canonical_nan(ScalarType::F32),
            expected_next: scalar_floats::canonical_nan(ScalarType::F32),
            is_float: true,
        },
        TypedCase {
            label: "f64_nan",
            ty: ScalarType::F64,
            init_expr: "    let vz: f64 = 0.0;\n    let v = vz / vz;\n",
            next_expr: "    let w: f64 = 3.5;\n",
            expected_init: scalar_floats::canonical_nan(ScalarType::F64),
            expected_next: i128::from(3.5f64.to_bits()),
            is_float: true,
        },
    ]
}

#[test]
fn compiled_typed_payload_programs_relate_through_f02() {
    for case in cases() {
        let source = typed_round_trip_program(case.ty, case.init_expr, case.next_expr);
        let module = admitted(&source);
        let tasks = module.checked.as_scoped_tasks().unwrap();
        let observation = execute_task_module(tasks, &TaskExecutionScript::default()).unwrap();

        let encoded = reference_trace(&observation)
            .unwrap_or_else(|e| panic!("{}: reference_trace failed: {e:?}", case.label));
        assert!(
            encoded.contains(&ObservedEvent::TypedAllocated {
                task: 0,
                buffer: 1,
                ty: case.ty,
                payload: case.expected_init,
            }),
            "{}: missing TypedAllocated in {encoded:?}",
            case.label
        );
        assert!(
            encoded.contains(&ObservedEvent::TypedWritten {
                task: 1,
                buffer: 1,
                ty: case.ty,
                value: case.expected_next,
            }),
            "{}: missing TypedWritten in {encoded:?}",
            case.label
        );
        assert!(
            encoded.contains(&ObservedEvent::TypedRead {
                task: 0,
                buffer: 1,
                ty: case.ty,
                value: case.expected_next,
            }),
            "{}: missing final TypedRead in {encoded:?}",
            case.label
        );

        let order = AdmittedCausalOrder::derive(&observation)
            .unwrap_or_else(|e| panic!("{}: derive failed: {e:?}", case.label));
        let rendered = render_task_observation(&observation);
        let parsed = parse_observed_trace(&rendered)
            .unwrap_or_else(|e| panic!("{}: parse failed: {e:?}\n{rendered}", case.label));
        assert_eq!(parsed, encoded, "{}", case.label);
        assert!(
            relate(&order, &parsed).unwrap().is_reference_order(),
            "{}",
            case.label
        );
        assert!(!order.edges().is_empty(), "{}", case.label);
    }

    // Borrowed (read-loaned) typed buffer relates and produces Loan -> TypedRead edges.
    let loan_source = typed_loan_program(ScalarType::U8, "    let v: u8 = 99;\n");
    let loan_module = admitted(&loan_source);
    let loan_tasks = loan_module.checked.as_scoped_tasks().unwrap();
    let loan_obs = execute_task_module(loan_tasks, &TaskExecutionScript::default()).unwrap();
    let loan_order = AdmittedCausalOrder::derive(&loan_obs).expect("typed loan order");
    let loan_parsed = parse_observed_trace(&render_task_observation(&loan_obs)).unwrap();
    assert!(relate(&loan_order, &loan_parsed).is_ok());
    let loan_idx = loan_order
        .events()
        .iter()
        .position(|e| {
            matches!(
                e,
                ObservedEvent::Loaned {
                    borrower: 1,
                    buffer: 1
                }
            )
        })
        .unwrap();
    let read_idx = loan_order
        .events()
        .iter()
        .position(|e| {
            matches!(
                e,
                ObservedEvent::TypedRead {
                    task: 1,
                    buffer: 1,
                    ..
                }
            )
        })
        .unwrap();
    assert!(loan_order.edges().contains(&(loan_idx, read_idx)));
}

#[test]
fn mutated_value_retyped_payload_and_malformed_lines_fail_closed() {
    let source = typed_round_trip_program(
        ScalarType::U8,
        "    let v: u8 = 7;\n",
        "    let w: u8 = 42;\n",
    );
    let module = admitted(&source);
    let tasks = module.checked.as_scoped_tasks().unwrap();
    let observation = execute_task_module(tasks, &TaskExecutionScript::default()).unwrap();
    let order = AdmittedCausalOrder::derive(&observation).unwrap();
    let rendered = render_task_observation(&observation);
    assert!(rendered.contains("QCORE_BUFFER_READ 0 1 U8 42\n"));

    // 1. Mutated read value -> refused by both declare (PayloadMismatch) and relate (EventMultisetMismatch).
    let mutated = rendered.replace(
        "QCORE_BUFFER_READ 0 1 U8 42\n",
        "QCORE_BUFFER_READ 0 1 U8 43\n",
    );
    let mutated_events = parse_observed_trace(&mutated).unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(mutated_events.clone()),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );
    assert_eq!(
        relate(&order, &mutated_events),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );

    // 2. Changed payload type on read (same value 42, wrong type U16) -> PayloadMismatch & EventMultisetMismatch.
    let retyped = rendered.replace(
        "QCORE_BUFFER_READ 0 1 U8 42\n",
        "QCORE_BUFFER_READ 0 1 U16 42\n",
    );
    let retyped_events = parse_observed_trace(&retyped).unwrap();
    assert_eq!(
        AdmittedCausalOrder::declare(retyped_events.clone()),
        Err(TraceRelationViolation::PayloadMismatch { buffer: 1 })
    );
    assert_eq!(
        relate(&order, &retyped_events),
        Err(TraceRelationViolation::EventMultisetMismatch)
    );

    // 3. Malformed trace line -> parse error.
    let malformed = rendered.replace(
        "QCORE_BUFFER_READ 0 1 U8 42\n",
        "QCORE_BUFFER_READ 0 1 U8 999\n",
    );
    assert!(parse_observed_trace(&malformed).is_err());
    let malformed_i32_tag = rendered.replace(
        "QCORE_BUFFER_READ 0 1 U8 42\n",
        "QCORE_BUFFER_READ 0 1 I32 42\n",
    );
    assert!(parse_observed_trace(&malformed_i32_tag).is_err());
}

#[test]
fn i32_buffers_stay_on_untouched_i32_events() {
    let source = typed_round_trip_program(
        ScalarType::I32,
        "    let v: i32 = 11;\n",
        "    let w: i32 = 22;\n",
    );
    let module = admitted(&source);
    let tasks = module.checked.as_scoped_tasks().unwrap();
    let observation = execute_task_module(tasks, &TaskExecutionScript::default()).unwrap();
    let encoded = reference_trace(&observation).unwrap();
    assert!(encoded.iter().all(|event| !matches!(
        event,
        ObservedEvent::TypedAllocated { .. }
            | ObservedEvent::TypedRead { .. }
            | ObservedEvent::TypedWritten { .. }
    )));
    let order = AdmittedCausalOrder::derive(&observation).unwrap();
    let parsed = parse_observed_trace(&render_task_observation(&observation)).unwrap();
    assert_eq!(parsed, encoded);
    assert!(relate(&order, &parsed).unwrap().is_reference_order());
}

#[cfg(unix)]
#[test]
fn native_typed_payload_traces_relate_to_reference_order() {
    use std::process::Command;

    let builds: [(&str, &[&str]); 3] = [
        (
            "O0-ubsan",
            &[
                "-O0",
                "-fsanitize=undefined,integer",
                "-fno-sanitize=float-divide-by-zero",
                "-fno-sanitize-recover=all",
            ],
        ),
        (
            "O2-ubsan",
            &[
                "-O2",
                "-fsanitize=undefined,integer",
                "-fno-sanitize=float-divide-by-zero",
                "-fno-sanitize-recover=all",
            ],
        ),
        ("O2", &["-O2"]),
    ];

    let mut index = 0usize;
    for case in cases() {
        let source = typed_round_trip_program(case.ty, case.init_expr, case.next_expr);
        let module = admitted(&source);
        let tasks = module.checked.as_scoped_tasks().unwrap();
        let observation = execute_task_module(tasks, &TaskExecutionScript::default()).unwrap();
        let order = AdmittedCausalOrder::derive(&observation).unwrap();

        let base_c = diagnostic_sink::instrument_typed(module.c_source.as_deref().unwrap(), false);
        let c = if case.is_float {
            qcore_compiler::diagnostic_log_c_emit::with_float_payloads(&base_c)
        } else {
            base_c
        };

        for (label, flags) in builds {
            index += 1;
            let dir = std::env::temp_dir().join(format!(
                "qcore-f02-typed-payloads-{}-{index}",
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("main.c"), &c).unwrap();
            let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into());
            let mut command = Command::new(compiler);
            command
                .args([
                    "-std=c11",
                    "-pthread",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-pedantic",
                    "-ffp-contract=off",
                ])
                .args(flags);
            if cfg!(target_os = "macos") {
                command.arg("-I").arg(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/tests/fixtures/apple-threads"
                ));
            }
            let out = command
                .arg(dir.join("main.c"))
                .arg("-o")
                .arg(dir.join("main"))
                .output()
                .expect("Clang is required for native F02 typed-payload check");
            assert!(
                out.status.success(),
                "{} {label}: {}",
                case.label,
                String::from_utf8_lossy(&out.stderr)
            );
            let run = Command::new(dir.join("main"))
                .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
                .output()
                .unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(
                String::from_utf8(run.stderr).unwrap(),
                "",
                "{} {label}",
                case.label
            );
            assert_eq!(run.status.code(), Some(0), "{} {label}", case.label);
            let stdout = String::from_utf8(run.stdout).unwrap();
            let observed = parse_observed_trace(&stdout)
                .unwrap_or_else(|e| panic!("{} {label}: {e:?}\n{stdout}", case.label));
            relate(&order, &observed)
                .unwrap_or_else(|v| panic!("{} {label}: {v:?}\n{stdout}", case.label));
        }
    }
}
