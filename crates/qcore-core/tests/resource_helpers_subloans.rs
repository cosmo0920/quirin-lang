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

//! Conformance suite for card `RESOURCE-HELPERS-SUBLOANS`.
//!
//! Exercises valid borrow-passing resource helper calls and verifies
//! fail-closed refusal of invalid subloan, relending, aliasing, and
//! returned-borrow patterns across `qcore_core::resource_calls` and
//! `qcore_core::ownership`. All fixtures are pure Rust IR (LLP64-safe).

use qcore_core::ownership::{Footprint, OwnershipError, OwnershipOp, check_ownership};
use qcore_core::resource_calls::{
    Argument, Function, Parameter, Program, RefusalCategory, ReturnValue, Statement, Type, check,
};
use qcore_core::std_buffer::{BUFFER_RESOURCE_TYPE, BYTE_AXIS, BufferEvent, BufferOperand};

fn parameter(name: &str, ty: Type) -> Parameter {
    Parameter {
        name: name.into(),
        ty,
    }
}

fn function(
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
fn valid_shared_borrow_aliasing_two_read_parameters() {
    let compare = function(
        "compare",
        vec![
            parameter("left", Type::ReadBytes),
            parameter("right", Type::ReadBytes),
        ],
        Type::I32,
        vec![
            Statement::Buffer(BufferEvent::Load {
                binding: "a".into(),
                name: "left".into(),
                index: BufferOperand::Literal(0),
            }),
            Statement::Buffer(BufferEvent::Load {
                binding: "b".into(),
                name: "right".into(),
                index: BufferOperand::Literal(3),
            }),
            Statement::Return(ReturnValue::Scalar(BufferOperand::Scalar("b".into()))),
        ],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "buf".into(),
                extent: 4,
            }),
            Statement::Call {
                binding: Some("v".into()),
                callee: 0,
                arguments: vec![
                    Argument::Borrow("buf".into()),
                    Argument::Borrow("buf".into()),
                ],
            },
            Statement::Buffer(BufferEvent::Release { name: "buf".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let checked = check(Program {
        functions: vec![compare, main],
        entry: 1,
    })
    .expect("two shared read borrows of the same owner must be admitted");
    assert_eq!(checked.minimum_extents(0), Some([1, 4].as_slice()));
    assert!(
        checked
            .ownership_operations()
            .iter()
            .any(|op| matches!(op, OwnershipOp::BorrowShared { .. }))
    );
}

#[test]
fn valid_sequential_read_then_write_borrow_calls() {
    let reader = function(
        "reader",
        vec![parameter("view", Type::ReadBytes)],
        Type::I32,
        vec![
            Statement::Buffer(BufferEvent::Load {
                binding: "byte".into(),
                name: "view".into(),
                index: BufferOperand::Literal(1),
            }),
            Statement::Return(ReturnValue::Scalar(BufferOperand::Scalar("byte".into()))),
        ],
    );
    let writer = function(
        "writer",
        vec![
            parameter("dst", Type::WriteBytes),
            parameter("val", Type::I32),
        ],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Store {
                name: "dst".into(),
                index: BufferOperand::Literal(1),
                value: BufferOperand::Scalar("val".into()),
            }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "buf".into(),
                extent: 2,
            }),
            Statement::Call {
                binding: Some("old".into()),
                callee: 0,
                arguments: vec![Argument::Borrow("buf".into())],
            },
            Statement::Call {
                binding: None,
                callee: 1,
                arguments: vec![
                    Argument::Lend("buf".into()),
                    Argument::Scalar(BufferOperand::Scalar("old".into())),
                ],
            },
            Statement::Buffer(BufferEvent::Release { name: "buf".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let checked = check(Program {
        functions: vec![reader, writer, main],
        entry: 2,
    })
    .expect("sequential shared then exclusive borrows must be admitted");
    assert!(
        checked
            .ownership_operations()
            .iter()
            .any(|op| matches!(op, OwnershipOp::BorrowShared { .. }))
    );
    assert!(
        checked
            .ownership_operations()
            .iter()
            .any(|op| matches!(op, OwnershipOp::BorrowMutable { .. }))
    );
}

#[test]
fn valid_owned_pass_through_propagates_nested_borrow_extent() {
    let probe = function(
        "probe",
        vec![parameter("view", Type::ReadBytes)],
        Type::I32,
        vec![
            Statement::Buffer(BufferEvent::Load {
                binding: "v".into(),
                name: "view".into(),
                index: BufferOperand::Literal(5),
            }),
            Statement::Return(ReturnValue::Scalar(BufferOperand::Scalar("v".into()))),
        ],
    );
    let forward = function(
        "forward",
        vec![parameter("owned", Type::OwnedBytes)],
        Type::OwnedBytes,
        vec![
            Statement::Call {
                binding: Some("v".into()),
                callee: 0,
                arguments: vec![Argument::Borrow("owned".into())],
            },
            Statement::Return(ReturnValue::Move("owned".into())),
        ],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "buf".into(),
                extent: 6,
            }),
            Statement::Call {
                binding: Some("back".into()),
                callee: 1,
                arguments: vec![Argument::Move("buf".into())],
            },
            Statement::Buffer(BufferEvent::Release {
                name: "back".into(),
            }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let checked = check(Program {
        functions: vec![probe, forward, main],
        entry: 2,
    })
    .expect("owned pass-through borrowing to leaf helper must discharge extent 6");
    assert_eq!(checked.minimum_extents(0), Some([6].as_slice()));
    assert_eq!(checked.minimum_extents(1), Some([6].as_slice()));
}

#[test]
fn refuses_read_borrow_return_type_fail_closed() {
    let bad_helper = function(
        "ret_read",
        vec![parameter("x", Type::ReadBytes)],
        Type::ReadBytes,
        vec![Statement::Return(ReturnValue::Move("x".into()))],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 1,
            }),
            Statement::Call {
                binding: Some("r".into()),
                callee: 0,
                arguments: vec![Argument::Borrow("b".into())],
            },
            Statement::Buffer(BufferEvent::Release { name: "b".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![bad_helper, main],
        entry: 1,
    })
    .expect_err("ReadBytes return type must fail closed");
    assert_eq!(refusal.function, 0);
}

#[test]
fn refuses_write_borrow_return_type_fail_closed() {
    let bad_helper = function(
        "ret_write",
        vec![parameter("x", Type::WriteBytes)],
        Type::WriteBytes,
        vec![Statement::Return(ReturnValue::Move("x".into()))],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 1,
            }),
            Statement::Call {
                binding: Some("w".into()),
                callee: 0,
                arguments: vec![Argument::Lend("b".into())],
            },
            Statement::Buffer(BufferEvent::Release { name: "b".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![bad_helper, main],
        entry: 1,
    })
    .expect_err("WriteBytes return type must fail closed");
    assert_eq!(refusal.function, 0);
}

#[test]
fn refuses_returning_borrowed_parameter_as_owned() {
    for (param_ty, arg) in [
        (Type::ReadBytes, Argument::Borrow("b".into())),
        (Type::WriteBytes, Argument::Lend("b".into())),
    ] {
        let escape = function(
            "escape",
            vec![parameter("x", param_ty)],
            Type::OwnedBytes,
            vec![Statement::Return(ReturnValue::Move("x".into()))],
        );
        let main = function(
            "main",
            vec![],
            Type::Unit,
            vec![
                Statement::Buffer(BufferEvent::Acquire {
                    name: "b".into(),
                    extent: 1,
                }),
                Statement::Call {
                    binding: Some("stolen".into()),
                    callee: 0,
                    arguments: vec![arg],
                },
                Statement::Buffer(BufferEvent::Release {
                    name: "stolen".into(),
                }),
                Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        );
        let refusal = check(Program {
            functions: vec![escape, main],
            entry: 1,
        })
        .expect_err("returning a borrowed parameter as OwnedBytes must fail closed");
        assert_eq!(refusal.category, RefusalCategory::Ownership);
        assert!(
            refusal
                .message
                .contains("owned return requires live owned bytes")
        );
    }
}

#[test]
fn refuses_relending_borrowed_parameter_to_nested_helper() {
    for (outer_ty, outer_arg, inner_ty, inner_arg) in [
        (
            Type::ReadBytes,
            Argument::Borrow("b".into()),
            Type::ReadBytes,
            Argument::Borrow("x".into()),
        ),
        (
            Type::ReadBytes,
            Argument::Borrow("b".into()),
            Type::WriteBytes,
            Argument::Lend("x".into()),
        ),
        (
            Type::WriteBytes,
            Argument::Lend("b".into()),
            Type::ReadBytes,
            Argument::Borrow("x".into()),
        ),
        (
            Type::WriteBytes,
            Argument::Lend("b".into()),
            Type::WriteBytes,
            Argument::Lend("x".into()),
        ),
    ] {
        let leaf = function(
            "leaf",
            vec![parameter("y", inner_ty)],
            Type::Unit,
            vec![Statement::Return(ReturnValue::Unit)],
        );
        let middle = function(
            "middle",
            vec![parameter("x", outer_ty)],
            Type::Unit,
            vec![
                Statement::Call {
                    binding: None,
                    callee: 0,
                    arguments: vec![inner_arg],
                },
                Statement::Return(ReturnValue::Unit),
            ],
        );
        let main = function(
            "main",
            vec![],
            Type::Unit,
            vec![
                Statement::Buffer(BufferEvent::Acquire {
                    name: "b".into(),
                    extent: 2,
                }),
                Statement::Call {
                    binding: None,
                    callee: 1,
                    arguments: vec![outer_arg],
                },
                Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        );
        let refusal = check(Program {
            functions: vec![leaf, middle, main],
            entry: 2,
        })
        .expect_err("reborrowing/relending a borrowed parameter must fail closed in v1");
        assert_eq!(refusal.category, RefusalCategory::Ownership);
        assert!(refusal.message.contains("borrow requires live owned bytes"));
    }
}

#[test]
fn refuses_incompatible_aliasing_modes_in_one_call() {
    let cases = [
        (
            vec![
                parameter("a", Type::WriteBytes),
                parameter("b", Type::WriteBytes),
            ],
            vec![Statement::Return(ReturnValue::Unit)],
            vec![Argument::Lend("buf".into()), Argument::Lend("buf".into())],
        ),
        (
            vec![
                parameter("a", Type::WriteBytes),
                parameter("b", Type::ReadBytes),
            ],
            vec![Statement::Return(ReturnValue::Unit)],
            vec![Argument::Lend("buf".into()), Argument::Borrow("buf".into())],
        ),
        (
            vec![
                parameter("a", Type::OwnedBytes),
                parameter("b", Type::WriteBytes),
            ],
            vec![
                Statement::Buffer(BufferEvent::Release { name: "a".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
            vec![Argument::Move("buf".into()), Argument::Lend("buf".into())],
        ),
        (
            vec![
                parameter("a", Type::OwnedBytes),
                parameter("b", Type::OwnedBytes),
            ],
            vec![
                Statement::Buffer(BufferEvent::Release { name: "a".into() }),
                Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
            vec![Argument::Move("buf".into()), Argument::Move("buf".into())],
        ),
    ];

    for (params, helper_body, args) in cases {
        let helper = function("alias_target", params, Type::Unit, helper_body);
        let main = function(
            "main",
            vec![],
            Type::Unit,
            vec![
                Statement::Buffer(BufferEvent::Acquire {
                    name: "buf".into(),
                    extent: 4,
                }),
                Statement::Call {
                    binding: None,
                    callee: 0,
                    arguments: args,
                },
                Statement::Buffer(BufferEvent::Release { name: "buf".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        );
        let refusal = check(Program {
            functions: vec![helper, main],
            entry: 1,
        })
        .expect_err("incompatible owned/write aliasing in a single call must fail closed");
        assert_eq!(refusal.category, RefusalCategory::Ownership);
        assert!(refusal.message.contains("incompatible owned/borrow modes"));
    }
}

#[test]
fn refuses_local_lend_event_inside_resource_helper() {
    let helper = function(
        "local_lend",
        vec![parameter("x", Type::OwnedBytes)],
        Type::OwnedBytes,
        vec![
            Statement::Buffer(BufferEvent::Lend {
                binding: "sub".into(),
                name: "x".into(),
                low: BufferOperand::Literal(0),
                high: BufferOperand::Literal(1),
            }),
            Statement::Return(ReturnValue::Move("x".into())),
        ],
    );
    let main = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 2,
            }),
            Statement::Call {
                binding: Some("out".into()),
                callee: 0,
                arguments: vec![Argument::Move("b".into())],
            },
            Statement::Buffer(BufferEvent::Release { name: "out".into() }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![helper, main],
        entry: 1,
    })
    .expect_err("local BufferEvent::Lend inside resource helper must fail closed");
    assert!(refusal.message.contains("local lends"));
}

#[test]
fn refuses_writing_shared_borrow_and_dropping_any_borrow_parameter() {
    let bad_write = function(
        "bad_write",
        vec![parameter("x", Type::ReadBytes)],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Store {
                name: "x".into(),
                index: BufferOperand::Literal(0),
                value: BufferOperand::Literal(7),
            }),
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let main_write = function(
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
        functions: vec![bad_write, main_write],
        entry: 1,
    })
    .expect_err("writing through a ReadBytes borrow must fail closed");
    assert_eq!(refusal.category, RefusalCategory::Ownership);
    assert!(refusal.message.contains("read authority only"));

    for (param_ty, arg) in [
        (Type::ReadBytes, Argument::Borrow("b".into())),
        (Type::WriteBytes, Argument::Lend("b".into())),
    ] {
        let bad_drop = function(
            "bad_drop",
            vec![parameter("x", param_ty)],
            Type::Unit,
            vec![
                Statement::Buffer(BufferEvent::Release { name: "x".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        );
        let main_drop = function(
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
                    arguments: vec![arg],
                },
                Statement::Buffer(BufferEvent::Release { name: "b".into() }),
                Statement::Return(ReturnValue::Unit),
            ],
        );
        let refusal = check(Program {
            functions: vec![bad_drop, main_drop],
            entry: 1,
        })
        .expect_err("dropping a borrowed parameter must fail closed");
        assert_eq!(refusal.category, RefusalCategory::Ownership);
        assert!(
            refusal
                .message
                .contains("borrowed bytes parameter cannot be dropped")
        );
    }
}

#[test]
fn refuses_borrowing_dropped_or_moved_buffer() {
    let reader = function(
        "reader",
        vec![parameter("x", Type::ReadBytes)],
        Type::Unit,
        vec![Statement::Return(ReturnValue::Unit)],
    );
    let main_after_drop = function(
        "main",
        vec![],
        Type::Unit,
        vec![
            Statement::Buffer(BufferEvent::Acquire {
                name: "b".into(),
                extent: 1,
            }),
            Statement::Buffer(BufferEvent::Release { name: "b".into() }),
            Statement::Call {
                binding: None,
                callee: 0,
                arguments: vec![Argument::Borrow("b".into())],
            },
            Statement::Return(ReturnValue::Unit),
        ],
    );
    let refusal = check(Program {
        functions: vec![reader, main_after_drop],
        entry: 1,
    })
    .expect_err("borrowing a dropped buffer must fail closed");
    assert_eq!(refusal.category, RefusalCategory::Ownership);
    assert!(refusal.message.contains("borrow requires live owned bytes"));
}

#[test]
fn ownership_ir_disjoint_subloans_admitted_and_overlapping_or_relend_refused() {
    // Positive: disjoint range subloans [0, 4) and [4, 8) are admitted.
    let disjoint_ops = vec![
        OwnershipOp::Acquire {
            id: 1,
            owner: "buf".into(),
            resource_type: BUFFER_RESOURCE_TYPE.into(),
            footprint: Footprint::single(BYTE_AXIS, 8),
        },
        OwnershipOp::LendRange {
            owner: "buf".into(),
            borrower: "left".into(),
            axis: BYTE_AXIS.into(),
            low: 0,
            high: 4,
            body: vec![OwnershipOp::LendRange {
                owner: "buf".into(),
                borrower: "right".into(),
                axis: BYTE_AXIS.into(),
                low: 4,
                high: 8,
                body: vec![
                    OwnershipOp::WriteRange {
                        place: "left".into(),
                        axis: BYTE_AXIS.into(),
                        low: 0,
                        high: 4,
                    },
                    OwnershipOp::WriteRange {
                        place: "right".into(),
                        axis: BYTE_AXIS.into(),
                        low: 4,
                        high: 8,
                    },
                ],
            }],
        },
        OwnershipOp::Drop("buf".into()),
    ];
    check_ownership(&disjoint_ops).expect("disjoint range subloans must be admitted");

    // Negative 1: overlapping range subloans [0, 5) and [4, 8) fail closed.
    let overlapping_ops = vec![
        OwnershipOp::Acquire {
            id: 1,
            owner: "buf".into(),
            resource_type: BUFFER_RESOURCE_TYPE.into(),
            footprint: Footprint::single(BYTE_AXIS, 8),
        },
        OwnershipOp::LendRange {
            owner: "buf".into(),
            borrower: "left".into(),
            axis: BYTE_AXIS.into(),
            low: 0,
            high: 5,
            body: vec![OwnershipOp::LendRange {
                owner: "buf".into(),
                borrower: "right".into(),
                axis: BYTE_AXIS.into(),
                low: 4,
                high: 8,
                body: vec![],
            }],
        },
        OwnershipOp::Drop("buf".into()),
    ];
    assert_eq!(
        check_ownership(&overlapping_ops),
        Err(OwnershipError::OverlappingLends("buf".into()))
    );

    // Negative 2: transitive relending of a range subloan fails closed.
    let relend_ops = vec![
        OwnershipOp::Acquire {
            id: 1,
            owner: "buf".into(),
            resource_type: BUFFER_RESOURCE_TYPE.into(),
            footprint: Footprint::single(BYTE_AXIS, 8),
        },
        OwnershipOp::LendRange {
            owner: "buf".into(),
            borrower: "outer".into(),
            axis: BYTE_AXIS.into(),
            low: 0,
            high: 4,
            body: vec![OwnershipOp::LendRange {
                owner: "outer".into(),
                borrower: "inner".into(),
                axis: BYTE_AXIS.into(),
                low: 0,
                high: 2,
                body: vec![],
            }],
        },
        OwnershipOp::Drop("buf".into()),
    ];
    assert_eq!(
        check_ownership(&relend_ops),
        Err(OwnershipError::LendOfBorrow("outer".into()))
    );

    // Negative 3: write outside the lent range fails closed.
    let out_of_range_ops = vec![
        OwnershipOp::Acquire {
            id: 1,
            owner: "buf".into(),
            resource_type: BUFFER_RESOURCE_TYPE.into(),
            footprint: Footprint::single(BYTE_AXIS, 8),
        },
        OwnershipOp::LendRange {
            owner: "buf".into(),
            borrower: "slice".into(),
            axis: BYTE_AXIS.into(),
            low: 0,
            high: 4,
            body: vec![OwnershipOp::WriteRange {
                place: "slice".into(),
                axis: BYTE_AXIS.into(),
                low: 3,
                high: 5,
            }],
        },
        OwnershipOp::Drop("buf".into()),
    ];
    assert_eq!(
        check_ownership(&out_of_range_ops),
        Err(OwnershipError::AccessOutsideLendRange("slice".into()))
    );
}
