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

//! Card RESOURCE-HELPERS-C-REFINEMENT: integration tests verifying C emission
//! refinement for checked `qcore_core::resource_calls` programs.
//!
//! Exercises:
//! 1. Admitted helper round-trip (owned move with post-call caller poisoning,
//!    read borrow as `const qcore_bytes *`, write lend as `qcore_bytes *`,
//!    load/store/extent runtime witnesses, and `qcore_bytes_drop`).
//! 2. Allocation-failure discipline (zero live owners at allocation time,
//!    `calloc` NULL guard exiting 86, and release-before-reacquire in helpers).
//! 3. Fail-closed refusal of unchecked, out-of-profile, or ownership/extent/
//!    byte-range-violating IR before a `Checked` token can reach `emit`.

use qcore_core::resource_calls::{
    Argument, Function, Parameter, Program, RefusalCategory, ReturnValue, Statement, Type, check,
};
use qcore_core::resource_calls_c_emit::emit;
use qcore_core::std_buffer::{BufferEvent, BufferOperand, MAX_EXTENT};

fn param(name: &str, ty: Type) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

fn func(
    name: &str,
    parameters: Vec<Parameter>,
    result: Type,
    statements: Vec<Statement>,
) -> Function {
    Function {
        name: name.into(),
        parameters,
        result,
        declared_effects: None,
        statements,
    }
}

fn round_trip_program() -> Program {
    let inspect = func(
        "inspect",
        vec![param("value", Type::ReadBytes)],
        Type::I32,
        vec![
            Statement::Buffer(BufferEvent::Load {
                binding: "seen".into(),
                name: "value".into(),
                index: BufferOperand::Literal(0),
            }),
            Statement::Return(ReturnValue::Scalar(BufferOperand::Scalar("seen".into()))),
        ],
    );
    let fill = func(
        "fill",
        vec![param("value", Type::WriteBytes), param("byte", Type::I32)],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Store {
                name: "value".into(),
                index: BufferOperand::Literal(1),
                value: BufferOperand::Scalar("byte".into()),
            }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let round_trip = func(
        "round_trip",
        vec![param("buf", Type::OwnedBytes)],
        Type::OwnedBytes,
        vec![
            Statement::Call {
                binding: Some("seen".into()),
                callee: 0,
                arguments: vec![Argument::Borrow("buf".into())],
            },
            Statement::Call {
                binding: None,
                callee: 1,
                arguments: vec![
                    Argument::Lend("buf".into()),
                    Argument::Scalar(BufferOperand::Scalar("seen".into())),
                ],
            },
            Statement::Return(ReturnValue::Move("buf".into())),
        ],
    );
    let main = func(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "raw".into(),
                extent: 2,
            }),
            Statement::Buffer(BufferEvent::Store {
                name: "raw".into(),
                index: BufferOperand::Literal(0),
                value: BufferOperand::Literal(42),
            }),
            Statement::Call {
                binding: Some("out".into()),
                callee: 2,
                arguments: vec![Argument::Move("raw".into())],
            },
            Statement::Buffer(BufferEvent::Extent {
                binding: "len".into(),
                name: "out".into(),
            }),
            Statement::Buffer(BufferEvent::Load {
                binding: "copied".into(),
                name: "out".into(),
                index: BufferOperand::Literal(1),
            }),
            Statement::Buffer(BufferEvent::Release { name: "out".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    Program {
        functions: vec![inspect, fill, round_trip, main],
        entry: 3,
    }
}

fn release_then_allocate_program() -> Program {
    let replace = func(
        "replace",
        vec![param("old", Type::OwnedBytes)],
        Type::OwnedBytes,
        vec![
            Statement::Buffer(BufferEvent::Release { name: "old".into() }),
            Statement::Buffer(BufferEvent::Acquire {
                name: "fresh".into(),
                extent: 4,
            }),
            Statement::Buffer(BufferEvent::Store {
                name: "fresh".into(),
                index: BufferOperand::Literal(3),
                value: BufferOperand::Literal(99),
            }),
            Statement::Return(ReturnValue::Move("fresh".into())),
        ],
    );
    let main = func(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "initial".into(),
                extent: 1,
            }),
            Statement::Call {
                binding: Some("next".into()),
                callee: 0,
                arguments: vec![Argument::Move("initial".into())],
            },
            Statement::Buffer(BufferEvent::Release {
                name: "next".into(),
            }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    Program {
        functions: vec![replace, main],
        entry: 1,
    }
}

#[test]
fn positive_admitted_helper_round_trip_emits_refined_c() {
    let checked = check(round_trip_program()).expect("round-trip helper program should check");
    let c_source = emit(&checked);

    // Function signatures reflect exact ownership/loan C ABI.
    assert!(c_source.contains("static int32_t qcore_f0(const qcore_bytes * q_p0)"));
    assert!(c_source.contains("static void qcore_f1(qcore_bytes * q_p0, int32_t q_p1)"));
    assert!(c_source.contains("static qcore_bytes qcore_f2(qcore_bytes q_p0)"));
    assert!(c_source.contains("static void qcore_f3(void)"));
    assert!(c_source.contains("int main(void) { qcore_f3(); return 0; }"));

    // Read borrow and write lend pass descriptor addresses; move passes by value
    // and poisons the caller's source descriptor immediately after the call.
    assert!(c_source.contains("qcore_f0(&q_p0)"));
    assert!(c_source.contains("qcore_f1(&q_p0, "));
    assert!(c_source.contains("qcore_bytes q_b2 = qcore_f2(q_b0);"));
    assert!(c_source.contains("q_b0.data = NULL; q_b0.len = 0u;"));

    // Runtime witnesses and drop-poisoning discipline are emitted.
    assert!(c_source.contains("if (data == NULL) { exit(86); }"));
    assert!(c_source.contains("free(value->data); value->data = NULL; value->len = 0u;"));
    assert!(c_source.contains("qcore_bytes_drop(&q_b2);"));
    assert!(c_source.contains("if (at >= len) { exit(86); }"));
    assert!(c_source.contains("if (at >= len || value < 0 || value > 255) { exit(86); }"));
}

#[test]
fn positive_allocation_failure_path_releases_before_allocating() {
    let checked = check(release_then_allocate_program())
        .expect("release-before-reacquire helper should check");
    let c_source = emit(&checked);

    assert!(c_source.contains("calloc(len, 1u)"));
    assert!(c_source.contains("if (data == NULL) { exit(86); }"));

    // Inside qcore_f0 (replace), qcore_bytes_drop(&q_p0) must precede qcore_bytes_new.
    let f0_start = c_source
        .find("static qcore_bytes qcore_f0(qcore_bytes q_p0) {")
        .expect("qcore_f0 definition must be emitted");
    let f0_body = &c_source[f0_start..];
    let drop_pos = f0_body
        .find("qcore_bytes_drop(&q_p0);")
        .expect("old owned parameter must be dropped");
    let alloc_pos = f0_body
        .find("qcore_bytes_new((size_t) 4u);")
        .expect("fresh buffer must be allocated");
    assert!(
        drop_pos < alloc_pos,
        "drop must occur before allocation so allocation failure strands zero live owners"
    );
}

#[test]
fn negative_allocation_failure_with_retained_owner_refuses_fail_closed() {
    // 1. Local allocation while another owner is live refuses.
    let local_live = Program {
        functions: vec![func(
            "main",
            vec![],
            Type::Unit,
            vec![
                Statement::Buffer(BufferEvent::Acquire {
                    name: "a".into(),
                    extent: 1,
                }),
                Statement::Buffer(BufferEvent::Acquire {
                    name: "b".into(),
                    extent: 1,
                }),
                Statement::Buffer(BufferEvent::Release { name: "a".into() }),
                Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        )],
        entry: 0,
    };
    let refusal = check(local_live).unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Ownership);
    assert!(refusal.message.contains("allocation failure would leave"));

    // 2. Transitive allocating helper called while caller retains an owned buffer
    //    (passed as borrow) refuses so exit(86) cannot leak caller storage.
    let alloc_with_borrow = func(
        "alloc_with_borrow",
        vec![param("r", Type::ReadBytes)],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "tmp".into(),
                extent: 1,
            }),
            Statement::Buffer(BufferEvent::Release { name: "tmp".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let caller_retains = func(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "owner".into(),
                extent: 1,
            }),
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![Argument::Borrow("owner".into())],
            },
            Statement::Buffer(BufferEvent::Release {
                name: "owner".into(),
            }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![alloc_with_borrow, caller_retains],
        entry: 1,
    })
    .unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Ownership);
    assert!(
        refusal
            .message
            .contains("helper allocation failure would strand caller-owned bytes")
    );
}

#[test]
fn negative_invalid_ir_refuses_before_c_emission() {
    // 1. Write through read-only borrow refuses.
    let write_read_loan = Program {
        functions: vec![
            func(
                "bad_write",
                vec![param("r", Type::ReadBytes)],
                Type::Unit,
                vec![
                    Statement::Buffer(BufferEvent::Store {
                        name: "r".into(),
                        index: BufferOperand::Literal(0),
                        value: BufferOperand::Literal(1),
                    }),
                    Statement::Return(ReturnValue::Unit),
                ],
            ),
            func(
                "main",
                vec![],
                Type::Unit,
                vec![
                    Statement::Buffer(BufferEvent::Acquire {
                        name: "b".into(),
                        extent: 1,
                    }),
                    Statement::Call {
                        binding: None,
                        callee: 0,
                        arguments: vec![Argument::Borrow("b".into())],
                    },
                    Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                    Statement::Return(ReturnValue::Unit),
                ],
            ),
        ],
        entry: 1,
    };
    let refusal = check(write_read_loan).unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Ownership);

    // 2. Dropping a borrowed parameter refuses.
    let drop_loan = Program {
        functions: vec![
            func(
                "bad_drop",
                vec![param("w", Type::WriteBytes)],
                Type::Unit,
                vec![
                    Statement::Buffer(BufferEvent::Release { name: "w".into() }),
                    Statement::Return(ReturnValue::Unit),
                ],
            ),
            func(
                "main",
                vec![],
                Type::Unit,
                vec![
                    Statement::Buffer(BufferEvent::Acquire {
                        name: "b".into(),
                        extent: 1,
                    }),
                    Statement::Call {
                        binding: None,
                        callee: 0,
                        arguments: vec![Argument::Lend("b".into())],
                    },
                    Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                    Statement::Return(ReturnValue::Unit),
                ],
            ),
        ],
        entry: 1,
    };
    let refusal = check(drop_loan).unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Ownership);
    assert!(
        refusal
            .message
            .contains("borrowed bytes parameter cannot be dropped")
    );

    // 3. Insufficient caller extent for callee access refuses.
    let short_extent = Program {
        functions: vec![
            func(
                "needs_two",
                vec![param("r", Type::ReadBytes)],
                Type::I32,
                vec![
                    Statement::Buffer(BufferEvent::Load {
                        binding: "v".into(),
                        name: "r".into(),
                        index: BufferOperand::Literal(1),
                    }),
                    Statement::Return(ReturnValue::Scalar(BufferOperand::Scalar("v".into()))),
                ],
            ),
            func(
                "main",
                vec![],
                Type::Unit,
                vec![
                    Statement::Buffer(BufferEvent::Acquire {
                        name: "b".into(),
                        extent: 1,
                    }),
                    Statement::Call {
                        binding: Some("v".into()),
                        callee: 0,
                        arguments: vec![Argument::Borrow("b".into())],
                    },
                    Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                    Statement::Return(ReturnValue::Unit),
                ],
            ),
        ],
        entry: 1,
    };
    let refusal = check(short_extent).unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Extent);

    // 4. Oversized acquisition extent refuses before emission.
    let oversized = Program {
        functions: vec![func(
            "main",
            vec![],
            Type::Unit,
            vec![
                Statement::Buffer(BufferEvent::Acquire {
                    name: "b".into(),
                    extent: MAX_EXTENT + 1,
                }),
                Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        )],
        entry: 0,
    };
    let refusal = check(oversized).unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Extent);

    // 5. Out-of-range byte value (> 255) refuses via buffer certificate check.
    let bad_byte = Program {
        functions: vec![func(
            "main",
            vec![],
            Type::Unit,
            vec![
                Statement::Buffer(BufferEvent::Acquire {
                    name: "b".into(),
                    extent: 1,
                }),
                Statement::Buffer(BufferEvent::Store {
                    name: "b".into(),
                    index: BufferOperand::Literal(0),
                    value: BufferOperand::Literal(256),
                }),
                Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        )],
        entry: 0,
    };
    let refusal = check(bad_byte).unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Certificate);
}

#[cfg(unix)]
#[test]
fn positive_emitted_c_compiles_with_werror_and_executes_cleanly() {
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Scratch(PathBuf);
    impl Scratch {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "qcore-resource-helpers-c-refinement-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let compiler = std::env::var("QCORE_CLANG").unwrap_or_else(|_| "clang".into());
    for (label, program) in [
        ("round_trip", round_trip_program()),
        ("release_then_allocate", release_then_allocate_program()),
    ] {
        let c_source = emit(&check(program).expect("admitted refinement fixture must check"));
        let scratch = Scratch::new();
        let c_path = scratch.0.join(format!("{label}.c"));
        let bin_path = scratch.0.join(label);
        std::fs::write(&c_path, &c_source).unwrap();

        let build = Command::new(&compiler)
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-pedantic"])
            .arg(&c_path)
            .arg("-o")
            .arg(&bin_path)
            .output()
            .expect("clang must be available to compile emitted C");
        assert!(
            build.status.success(),
            "{label} failed to compile with -Werror:\n{}\n--- C ---\n{c_source}",
            String::from_utf8_lossy(&build.stderr)
        );

        let run = Command::new(&bin_path)
            .output()
            .expect("compiled binary must execute");
        assert!(
            run.status.success(),
            "{label} exited nonzero: {:?}\nstderr: {}",
            run.status,
            String::from_utf8_lossy(&run.stderr)
        );
    }
}
