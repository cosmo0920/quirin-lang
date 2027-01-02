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

//! Card `WRITE-LEND-RELEND` — non-transitive write-lend conformance boundary.
//!
//! Pins the exact fail-closed boundary across both `qcore_core::ownership`
//! (`OwnershipOp::LendRange`, `OwnershipError::LendOfBorrow`,
//! `OwnershipError::OverlappingLends`) and `qcore_core::std_buffer`
//! (`BufferEvent::Lend`, `LendRefusal::NotLendable`):
//! - Negative fail-closed controls:
//!   - attempting a transitive re-lend from an active write loan (narrowed,
//!     identical, or empty sub-range) is refused fail-closed;
//!   - attempting a write lend from a whole shared or mutable borrow is
//!     refused fail-closed;
//!   - attempting to lend an overlapping range concurrently from an already-lent
//!     owner is refused fail-closed;
//!   - accessing (reading, writing, or dropping) the owner on a lent byte while
//!     the write lend is live is refused fail-closed;
//!   - writing outside the borrower's lent range or dropping the borrower is
//!     refused fail-closed.
//! - Positive controls:
//!   - direct `owner -> borrower` write lend, borrower write inside the lent
//!     range, and clean return to the owner succeeds (in both the ownership IR
//!     and `std_buffer`);
//!   - two disjoint non-transitive lends from the owner are both admitted and
//!     cleanly returned.

use qcore_core::ownership::{Footprint, OwnershipError, OwnershipOp, check_ownership};
use qcore_core::scalar_types::FloatEffects;
use qcore_core::std_buffer::{
    BUFFER_RESOURCE_TYPE, BYTE_AXIS, BufferError, BufferEvent, BufferOperand, BufferProgram,
    LendRefusal, check_buffer_program,
};
use qcore_core::typed_errors::{Effect, EffectRow};

fn acquire_bytes(id: u64, owner: &str, bytes: u64) -> OwnershipOp {
    OwnershipOp::Acquire {
        id,
        owner: owner.to_owned(),
        resource_type: BUFFER_RESOURCE_TYPE.to_owned(),
        footprint: Footprint::single(BYTE_AXIS, bytes),
    }
}

fn lend_bytes(
    owner: &str,
    borrower: &str,
    low: u64,
    high: u64,
    body: Vec<OwnershipOp>,
) -> OwnershipOp {
    OwnershipOp::LendRange {
        owner: owner.to_owned(),
        borrower: borrower.to_owned(),
        axis: BYTE_AXIS.to_owned(),
        low,
        high,
        body,
    }
}

fn write_byte(place: &str, index: u64) -> OwnershipOp {
    OwnershipOp::WriteRange {
        place: place.to_owned(),
        axis: BYTE_AXIS.to_owned(),
        low: index,
        high: index + 1,
    }
}

fn read_byte(place: &str, index: u64) -> OwnershipOp {
    OwnershipOp::ReadRange {
        place: place.to_owned(),
        axis: BYTE_AXIS.to_owned(),
        low: index,
        high: index + 1,
    }
}

fn buffer_program(events: Vec<BufferEvent>) -> BufferProgram {
    BufferProgram {
        entry: "main".to_owned(),
        declared_effects: EffectRow::new([Effect::Alloc, Effect::Mut]),
        records: Vec::new(),
        events,
        float_effects: FloatEffects::default(),
    }
}

#[test]
fn transitive_relend_from_range_loan_refuses_fail_closed() {
    // Narrowed sub-range [1, 3) from a live loan [0, 4) must refuse with
    // `LendOfBorrow`, never admitting a transitive sub-loan.
    let narrowed = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "loan",
            0,
            4,
            vec![lend_bytes(
                "loan",
                "sub_loan",
                1,
                3,
                vec![write_byte("sub_loan", 1)],
            )],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&narrowed),
        Err(OwnershipError::LendOfBorrow("loan".to_owned()))
    );

    // Even an empty sub-range [2, 2) from a loan must refuse fail-closed.
    let empty_sub = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "loan",
            0,
            4,
            vec![lend_bytes("loan", "sub_loan", 2, 2, Vec::new())],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&empty_sub),
        Err(OwnershipError::LendOfBorrow("loan".to_owned()))
    );
}

#[test]
fn transitive_relend_from_whole_borrows_refuses_fail_closed() {
    let from_shared = vec![
        acquire_bytes(1, "buf", 8),
        OwnershipOp::BorrowShared {
            owner: "buf".to_owned(),
            borrower: "r".to_owned(),
            body: vec![lend_bytes("r", "sub", 0, 4, vec![write_byte("sub", 0)])],
        },
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&from_shared),
        Err(OwnershipError::LendOfBorrow("r".to_owned()))
    );

    let from_mutable = vec![
        acquire_bytes(1, "buf", 8),
        OwnershipOp::BorrowMutable {
            owner: "buf".to_owned(),
            borrower: "m".to_owned(),
            body: vec![lend_bytes("m", "sub", 0, 4, vec![write_byte("sub", 0)])],
        },
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&from_mutable),
        Err(OwnershipError::LendOfBorrow("m".to_owned()))
    );
}

#[test]
fn overlapping_concurrent_lend_from_owner_refuses_fail_closed() {
    let overlapping = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "left",
            0,
            5,
            vec![lend_bytes(
                "buf",
                "right",
                4,
                8,
                vec![write_byte("right", 4)],
            )],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&overlapping),
        Err(OwnershipError::OverlappingLends("buf".to_owned()))
    );

    // Same-range concurrent lend also refuses.
    let duplicate_range = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "first",
            2,
            6,
            vec![lend_bytes(
                "buf",
                "second",
                2,
                6,
                vec![write_byte("second", 2)],
            )],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&duplicate_range),
        Err(OwnershipError::OverlappingLends("buf".to_owned()))
    );
}

#[test]
fn owner_access_and_drop_while_lent_refuse_fail_closed() {
    // Owner write to a byte inside the lent range refuses.
    let owner_write = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "loan",
            2,
            6,
            vec![write_byte("loan", 2), write_byte("buf", 3)],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&owner_write),
        Err(OwnershipError::OwnerMutationWhileBorrowed("buf".to_owned()))
    );

    // Owner read of a byte inside the lent range refuses.
    let owner_read = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "loan",
            2,
            6,
            vec![write_byte("loan", 2), read_byte("buf", 5)],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&owner_read),
        Err(OwnershipError::OwnerAccessWhileMutablyBorrowed(
            "buf".to_owned()
        ))
    );

    // Rangeless owner read or write while lent refuses.
    let rangeless_owner_read = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "loan",
            2,
            6,
            vec![OwnershipOp::Read("buf".to_owned())],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&rangeless_owner_read),
        Err(OwnershipError::OwnerAccessWhileMutablyBorrowed(
            "buf".to_owned()
        ))
    );

    // Dropping the owner while lent refuses.
    let owner_drop = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "loan",
            2,
            6,
            vec![OwnershipOp::Drop("buf".to_owned())],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&owner_drop),
        Err(OwnershipError::DropWhileBorrowed("buf".to_owned()))
    );

    // Dropping the borrower or writing outside the borrower's range refuses.
    let borrower_drop = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "loan",
            2,
            6,
            vec![OwnershipOp::Drop("loan".to_owned())],
        ),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&borrower_drop),
        Err(OwnershipError::DropOfBorrow("loan".to_owned()))
    );

    let borrower_oob = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes("buf", "loan", 2, 6, vec![write_byte("loan", 6)]),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    assert_eq!(
        check_ownership(&borrower_oob),
        Err(OwnershipError::AccessOutsideLendRange("loan".to_owned()))
    );
}

#[test]
fn std_buffer_route_refuses_transitive_relend_fail_closed() {
    let program = buffer_program(vec![
        BufferEvent::Acquire {
            name: "store".to_owned(),
            extent: 8,
        },
        BufferEvent::Lend {
            binding: "part".to_owned(),
            name: "store".to_owned(),
            low: BufferOperand::Literal(0),
            high: BufferOperand::Literal(4),
        },
        BufferEvent::Lend {
            binding: "sub".to_owned(),
            name: "part".to_owned(),
            low: BufferOperand::Literal(0),
            high: BufferOperand::Literal(2),
        },
        BufferEvent::Store {
            name: "part".to_owned(),
            index: BufferOperand::Literal(0),
            value: BufferOperand::Literal(7),
        },
        BufferEvent::Release {
            name: "store".to_owned(),
        },
        BufferEvent::Return,
    ]);

    let errors = check_buffer_program(&program).expect_err("transitive re-lend must refuse");
    assert!(
        errors.iter().any(|err| matches!(
            err,
            BufferError::Lend {
                refusal: LendRefusal::NotLendable { name, reason },
                ..
            } if name == "part" && reason.contains("WRITE-LEND-RELEND")
        )),
        "expected WRITE-LEND-RELEND NotLendable refusal, got: {errors:?}"
    );
}

#[test]
fn positive_direct_owner_write_lend_and_return_succeeds() {
    // Ownership IR: direct owner -> borrower lend, borrower write inside
    // [2, 6), owner write outside [2, 6), return to owner, then owner write
    // inside [2, 6) and drop.
    let ops = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "loan",
            2,
            6,
            vec![
                write_byte("loan", 2),
                write_byte("loan", 5),
                write_byte("buf", 0),
                read_byte("buf", 7),
            ],
        ),
        // After return, full owner authority over [2, 6) is restored.
        write_byte("buf", 2),
        read_byte("buf", 5),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    let state = check_ownership(&ops).expect("direct owner write lend and return must succeed");
    assert_eq!(state.live().get(BYTE_AXIS), 0);

    // Two disjoint non-transitive lends directly from the owner also succeed.
    let disjoint_ops = vec![
        acquire_bytes(1, "buf", 8),
        lend_bytes(
            "buf",
            "left",
            0,
            4,
            vec![
                write_byte("left", 0),
                lend_bytes("buf", "right", 4, 8, vec![write_byte("right", 7)]),
                write_byte("left", 3),
            ],
        ),
        read_byte("buf", 0),
        read_byte("buf", 7),
        OwnershipOp::Drop("buf".to_owned()),
    ];
    let disjoint_state =
        check_ownership(&disjoint_ops).expect("disjoint direct owner lends must succeed");
    assert_eq!(disjoint_state.live().get(BYTE_AXIS), 0);

    // Buffer route: direct owner -> borrower lend, write, and clean return.
    let program = buffer_program(vec![
        BufferEvent::Acquire {
            name: "store".to_owned(),
            extent: 8,
        },
        BufferEvent::Lend {
            binding: "part".to_owned(),
            name: "store".to_owned(),
            low: BufferOperand::Literal(2),
            high: BufferOperand::Literal(6),
        },
        BufferEvent::Store {
            name: "part".to_owned(),
            index: BufferOperand::Literal(0),
            value: BufferOperand::Literal(42),
        },
        BufferEvent::Store {
            name: "store".to_owned(),
            index: BufferOperand::Literal(2),
            value: BufferOperand::Literal(99),
        },
        BufferEvent::Release {
            name: "store".to_owned(),
        },
        BufferEvent::Return,
    ]);
    let cert =
        check_buffer_program(&program).expect("direct std_buffer write lend and return must pass");
    assert_eq!(cert.lends.len(), 1);
    assert_eq!(cert.lends[0].binding, "part");
    assert_eq!(cert.lends[0].buffer, "store");
    assert_eq!(cert.lends[0].low, 2);
    assert_eq!(cert.lends[0].high, 6);
}
