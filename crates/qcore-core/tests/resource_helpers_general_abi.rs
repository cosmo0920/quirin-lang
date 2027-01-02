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

//! Card RESOURCE-HELPERS-GENERAL-ABI: conformance tests for the closed
//! executable resource-call ABI boundary in `qcore_core::resource_calls`.
//!
//! Positive controls verify all admitted parameter/return/argument/aliasing ABI
//! forms; negative controls verify that out-of-profile ABI forms fail closed
//! with explicit refusals.

use std::collections::BTreeSet;

use qcore_core::resource_calls::{
    Argument, Function, Parameter, Program, RefusalCategory, ReturnValue, Statement, Type, check,
};
use qcore_core::std_buffer::{BufferEvent, BufferOperand};
use qcore_core::typed_errors::{Effect, EffectRow};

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

#[test]
fn positive_admitted_abi_surface_and_shared_read_aliasing() {
    // Helper 0: (borrow<bytes>, borrow<bytes>) -> i32 (shared-read aliasing)
    let read_pair = func(
        "read_pair",
        vec![param("a", Type::ReadBytes), param("b", Type::ReadBytes)],
        Type::I32,
        vec![
            Statement::Buffer(BufferEvent::Load {
                binding: "first".into(),
                name: "a".into(),
                index: BufferOperand::Literal(0),
            }),
            Statement::Buffer(BufferEvent::Load {
                binding: "second".into(),
                name: "b".into(),
                index: BufferOperand::Literal(1),
            }),
            Statement::Return(ReturnValue::Scalar(BufferOperand::Scalar("second".into()))),
        ],
    );

    // Helper 1: (lend<bytes>, i32) -> unit with explicit `mut` effect
    let mut write_byte = func(
        "write_byte",
        vec![param("dst", Type::WriteBytes), param("val", Type::I32)],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Store {
                name: "dst".into(),
                index: BufferOperand::Literal(0),
                value: BufferOperand::Scalar("val".into()),
            }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    write_byte.declared_effects = Some(EffectRow::new(BTreeSet::from([Effect::Mut])));

    // Helper 2: (own<bytes>) -> own<bytes> round-trip preserving extent
    let round_trip = func(
        "round_trip",
        vec![param("buf", Type::OwnedBytes)],
        Type::OwnedBytes,
        vec![
            Statement::Call {
                binding: Some("v".into()),
                callee: 0,
                arguments: vec![
                    Argument::Borrow("buf".into()),
                    Argument::Borrow("buf".into()),
                ],
            },
            Statement::Call {
                binding: None,
                callee: 1,
                arguments: vec![
                    Argument::Lend("buf".into()),
                    Argument::Scalar(BufferOperand::Scalar("v".into())),
                ],
            },
            Statement::Return(ReturnValue::Move("buf".into())),
        ],
    );

    // Entry: () -> unit
    let entry = func(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "raw".into(),
                extent: 2,
            }),
            Statement::Call {
                binding: Some("out".into()),
                callee: 2,
                arguments: vec![Argument::Move("raw".into())],
            },
            Statement::Buffer(BufferEvent::Release { name: "out".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );

    let checked = check(Program {
        functions: vec![read_pair, write_byte, round_trip, entry],
        entry: 3,
    })
    .expect("closed resource-call ABI surface should be admitted");
    assert_eq!(checked.function_count(), 4);
    assert_eq!(checked.minimum_extents(0), Some([1, 2].as_slice()));
    assert_eq!(checked.minimum_extents(1), Some([1, 0].as_slice()));
    assert_eq!(checked.minimum_extents(2), Some([2].as_slice()));
}

#[test]
fn negative_unit_parameter_refuses_fail_closed() {
    let bad_helper = func(
        "takes_unit",
        vec![param("u", Type::Unit)],
        Type::Unit,
        vec![Statement::Return(ReturnValue::Unit)],
    );
    let entry = func(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![bad_helper, entry],
        entry: 1,
    })
    .unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Ordinary);
    assert!(refusal.message.contains("unit is not a parameter type"));
}

#[test]
fn negative_borrowed_return_types_refuse_upfront() {
    for borrowed_return in [Type::ReadBytes, Type::WriteBytes] {
        let helper = func(
            "returns_borrow",
            vec![param("x", Type::OwnedBytes)],
            borrowed_return,
            vec![Statement::Return(ReturnValue::Move("x".into()))],
        );
        let entry = func(
            "main",
            vec![],
            Type::Unit,
            vec![
                Statement::Buffer(BufferEvent::Acquire {
                    name: "b".into(),
                    extent: 1,
                }),
                Statement::Call {
                    binding: Some("leaked".into()),
                    callee: 0,
                    arguments: vec![Argument::Move("b".into())],
                },
                Statement::Return(ReturnValue::Unit),
            ],
        );
        let refusal = check(Program {
            functions: vec![helper, entry],
            entry: 1,
        })
        .unwrap_err();
        assert_eq!(refusal.function, 0);
        assert_eq!(refusal.statement, 0);
        assert_eq!(refusal.category, RefusalCategory::Ordinary);
        assert!(refusal.message.contains("borrowed results are unsupported"));
    }
}

#[test]
fn negative_non_nullary_or_non_unit_entry_refuses() {
    // Parameterized entry
    let param_entry = func(
        "main",
        vec![param("x", Type::I32)],
        Type::Unit,
        vec![Statement::Return(ReturnValue::Unit)],
    );
    let refusal = check(Program {
        functions: vec![param_entry],
        entry: 0,
    })
    .unwrap_err();
    assert!(
        refusal
            .message
            .contains("resource-calls.v1 entry is `() -> unit`")
    );

    // Non-unit return entry (i32)
    let scalar_entry = func(
        "main",
        vec![],
        Type::I32,
        vec![Statement::Return(ReturnValue::Scalar(
            BufferOperand::Literal(0),
        ))],
    );
    let refusal = check(Program {
        functions: vec![scalar_entry],
        entry: 0,
    })
    .unwrap_err();
    assert!(
        refusal
            .message
            .contains("resource-calls.v1 entry is `() -> unit`")
    );

    // Non-unit return entry (own<bytes>)
    let owned_entry = func(
        "main",
        vec![],
        Type::OwnedBytes,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 1,
            }),
            Statement::Return(ReturnValue::Move("b".into())),
        ],
    );
    let refusal = check(Program {
        functions: vec![owned_entry],
        entry: 0,
    })
    .unwrap_err();
    assert!(
        refusal
            .message
            .contains("resource-calls.v1 entry is `() -> unit`")
    );
}

#[test]
fn negative_relending_and_subborrowing_refuse_fail_closed() {
    let leaf_read = func(
        "leaf_read",
        vec![param("r", Type::ReadBytes)],
        Type::Unit,
        vec![Statement::Return(ReturnValue::Unit)],
    );
    let leaf_write = func(
        "leaf_write",
        vec![param("w", Type::WriteBytes)],
        Type::Unit,
        vec![Statement::Return(ReturnValue::Unit)],
    );

    // Subborrow from ReadBytes
    let subborrow_read = func(
        "subborrow_read",
        vec![param("p", Type::ReadBytes)],
        Type::Unit,
        vec![
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![Argument::Borrow("p".into())],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let entry_read = func(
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
                callee: 1,
                arguments: vec![Argument::Borrow("b".into())],
            },
            Statement::Buffer(BufferEvent::Release { name: "b".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![leaf_read, subborrow_read, entry_read],
        entry: 2,
    })
    .unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Ownership);
    assert!(refusal.message.contains("borrow requires live owned bytes"));

    // Relend from WriteBytes
    let relend_write = func(
        "relend_write",
        vec![param("p", Type::WriteBytes)],
        Type::Unit,
        vec![
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![Argument::Lend("p".into())],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let entry_write = func(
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
                callee: 1,
                arguments: vec![Argument::Lend("b".into())],
            },
            Statement::Buffer(BufferEvent::Release { name: "b".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![leaf_write, relend_write, entry_write],
        entry: 2,
    })
    .unwrap_err();
    assert_eq!(refusal.category, RefusalCategory::Ownership);
    assert!(refusal.message.contains("borrow requires live owned bytes"));
}

#[test]
fn negative_incompatible_aliasing_combinations_refuse() {
    let cases = [
        (
            vec![param("a", Type::WriteBytes), param("b", Type::WriteBytes)],
            vec![Argument::Lend("b".into()), Argument::Lend("b".into())],
        ),
        (
            vec![param("a", Type::WriteBytes), param("b", Type::ReadBytes)],
            vec![Argument::Lend("b".into()), Argument::Borrow("b".into())],
        ),
        (
            vec![param("a", Type::OwnedBytes), param("b", Type::WriteBytes)],
            vec![Argument::Move("b".into()), Argument::Lend("b".into())],
        ),
        (
            vec![param("a", Type::OwnedBytes), param("b", Type::OwnedBytes)],
            vec![Argument::Move("b".into()), Argument::Move("b".into())],
        ),
    ];
    for (params, args) in cases {
        let mut body: Vec<Statement> = params
            .iter()
            .filter(|p| p.ty == Type::OwnedBytes)
            .map(|p| {
                Statement::Buffer(BufferEvent::Release {
                    name: p.name.clone(),
                })
            })
            .collect();
        body.push(Statement::Return(ReturnValue::Unit));
        let helper = func("alias_bad", params, Type::Unit, body);
        let entry = func(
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
                    arguments: args,
                },
                Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        );
        let refusal = check(Program {
            functions: vec![helper, entry],
            entry: 1,
        })
        .unwrap_err();
        assert_eq!(refusal.category, RefusalCategory::Ownership);
        assert!(refusal.message.contains("incompatible owned/borrow modes"));
    }
}

#[test]
fn negative_argument_type_and_result_binding_mismatches_refuse() {
    // Argument type mismatch: passing Borrow to WriteBytes parameter
    let needs_write = func(
        "needs_write",
        vec![param("x", Type::WriteBytes)],
        Type::Unit,
        vec![Statement::Return(ReturnValue::Unit)],
    );
    let bad_arg_entry = func(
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
    );
    let refusal = check(Program {
        functions: vec![needs_write, bad_arg_entry],
        entry: 1,
    })
    .unwrap_err();
    assert!(refusal.message.contains("helper argument type mismatch"));

    // Binding a unit result refuses
    let unit_helper = func(
        "noop",
        vec![],
        Type::Unit,
        vec![Statement::Return(ReturnValue::Unit)],
    );
    let bind_unit_entry = func(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Call {
                binding: Some("bogus".into()),
                callee: 0,
                arguments: vec![],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![unit_helper, bind_unit_entry],
        entry: 1,
    })
    .unwrap_err();
    assert!(
        refusal
            .message
            .contains("unit helper result cannot be bound")
    );

    // Discarding an owned result refuses
    let alloc_helper = func(
        "make",
        vec![],
        Type::OwnedBytes,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "x".into(),
                extent: 1,
            }),
            Statement::Return(ReturnValue::Move("x".into())),
        ],
    );
    let drop_owned_result_entry = func(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![alloc_helper, drop_owned_result_entry],
        entry: 1,
    })
    .unwrap_err();
    assert!(
        refusal
            .message
            .contains("owned helper result must be bound")
    );
}

#[test]
fn negative_cyclic_and_uncalled_out_of_profile_helpers_refuse() {
    // Mutual recursion refuses
    let ping = func(
        "ping",
        vec![],
        Type::Unit,
        vec![
            Statement::Call {
                binding: None,
                callee: 1,
                arguments: vec![],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let pong = func(
        "pong",
        vec![],
        Type::Unit,
        vec![
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let entry_cycle = func(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![ping, pong, entry_cycle],
        entry: 2,
    })
    .unwrap_err();
    assert!(
        refusal
            .message
            .contains("recursive resource helper calls are unsupported")
    );

    // Uncalled separately-compiled-style helper refuses
    let uncalled = func(
        "exported_helper",
        vec![param("x", Type::OwnedBytes)],
        Type::OwnedBytes,
        vec![Statement::Return(ReturnValue::Move("x".into()))],
    );
    let entry_uncalled = func(
        "main",
        vec![],
        Type::Unit,
        vec![Statement::Return(ReturnValue::Unit)],
    );
    let refusal = check(Program {
        functions: vec![uncalled, entry_uncalled],
        entry: 1,
    })
    .unwrap_err();
    assert!(
        refusal
            .message
            .contains("every resource helper must be instantiated")
    );
}
