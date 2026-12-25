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

//! Card CALLEE-RETENTION-CLASS1: the retention clauses of resource
//! vocabulary version 1 (contract specification §C04.14, grammar G05), read
//! total-or-reject, and the withheld declaration's journey through the
//! environment (pin withholding, source recheck).

use std::collections::BTreeMap;

use qcore_contract::contract_loader::{check_source_assumptions, load_resource_contract_sources};
use qcore_schemas::contract::{ResourceContracts, ResourceParameterMode};
use qcore_schemas::contract_revision::PinMismatchReason;
use qcore_schemas::retained_by::{Retention, RetentionHolder};

fn load(text: &str) -> Result<ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([(
        "retained.qv".to_owned(),
        format!("module contract;\n{text}"),
    )]))
}

const KEEP: &str = "
extern fn keep(state: ptr<mut, u8>, src: ptr<const, u8>, n: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(src);
    ensures normal resource_borrowed(n);
    ensures normal resource_retained_by(src, state);
    ensures normal resource_holder_reset(state);
    ensures normal resource_return_none();
};

extern fn publish(value: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(value);
    ensures normal resource_retained_by(value, global);
    ensures normal resource_return_none();
};
";

#[test]
fn a_retaining_declaration_loads_and_is_withheld_from_the_function_map() {
    let contracts = load(KEEP).expect("loads");
    assert!(contracts.contract("keep").is_none());
    assert!(contracts.contract("publish").is_none());
    let keep = contracts.retaining_contract("keep").expect("retaining");
    assert_eq!(
        keep.retentions,
        [Retention {
            retained: 1,
            holder: RetentionHolder::Parameter { index: 0 },
            guard: None,
            descriptor: false,
        }]
    );
    assert_eq!(keep.resets, [0]);
    assert!(
        keep.contract
            .parameters
            .iter()
            .all(|mode| *mode == ResourceParameterMode::Borrowed)
    );
    let publish = contracts.retaining_contract("publish").expect("retaining");
    assert_eq!(publish.retentions[0].holder, RetentionHolder::Global);
    check_source_assumptions(&contracts).expect("the retained texts reload to the same tables");
}

#[test]
fn every_malformed_retention_rejects_the_whole_module() {
    let cases = [
        // The retained pointer must stay the caller's: borrowed.
        (
            "ensures normal resource_owned(src, nonnull); ensures normal resource_borrowed(state);",
            "resource_retained_by(src, state)",
        ),
        // A pointer does not retain itself.
        (
            "ensures normal resource_borrowed(src); ensures normal resource_borrowed(state);",
            "resource_retained_by(src, src)",
        ),
        // A scalar is not a holder.
        (
            "ensures normal resource_borrowed(src); ensures normal resource_borrowed(state);",
            "resource_retained_by(src, n)",
        ),
        // An unknown holder.
        (
            "ensures normal resource_borrowed(src); ensures normal resource_borrowed(state);",
            "resource_retained_by(src, nowhere)",
        ),
    ];
    for (modes, clause) in cases {
        let text = format!(
            "extern fn keep(state: ptr<mut, u8>, src: ptr<const, u8>, n: i32) -> i32
contract {{
    requires resource_contract_v1;
    {modes}
    ensures normal resource_borrowed(n);
    ensures normal {clause};
    ensures normal resource_return_none();
}};"
        );
        assert!(load(&text).is_err(), "{clause} with {modes}");
    }
    // A second retention of one pointer.
    assert!(
        load(
            "extern fn keep(state: ptr<mut, u8>, src: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state);
    ensures normal resource_retained_by(src, global);
    ensures normal resource_return_none();
};"
        )
        .is_err()
    );
    // A parameter named `global` makes the word ambiguous.
    assert!(
        load(
            "extern fn keep(global: ptr<mut, u8>, src: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(global);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, global);
    ensures normal resource_return_none();
};"
        )
        .is_err()
    );
    // Never beside a return-code disposition.
    assert!(
        load(
            "extern fn keep(state: ptr<mut, u8>, src: ptr<const, u8>, item: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(state);
    ensures normal resource_borrowed(src);
    ensures normal resource_retained_by(src, state);
    ensures normal resource_on_return(eq, 0, resource_consumed(item, nullable));
    ensures normal resource_on_return(ne, 0, resource_owned(item, nullable));
    ensures normal resource_return_none();
};"
        )
        .is_err()
    );
}

#[test]
fn a_withheld_retaining_declaration_returns_to_its_own_table() {
    let mut contracts = load(KEEP).expect("loads");
    contracts
        .withhold_for_pin_mismatch(
            "keep",
            "retained.qv".to_owned(),
            PinMismatchReason::NoLock,
            None,
            "test".to_owned(),
        )
        .expect("a pinned retaining declaration is withheld");
    assert!(contracts.retaining_contract("keep").is_none());
    assert!(contracts.contract("keep").is_none());
    check_source_assumptions(&contracts).expect("a withheld declaration is still declared");
    let resolved = contracts.with_human_holds_in_force().expect("one hold");
    assert!(resolved.retaining_contract("keep").is_some());
    assert!(
        resolved.contract("keep").is_none(),
        "a retention is never read as a plain borrow"
    );
}

/// Card FQ-34 (`OPENSSL-DESCRIPTOR-RETENTION`, §C04.14): a borrowed `i32`
/// carrying `resource_kind(fd, descriptor)` may be retained; the kind moves
/// into the retention and the custody contract keeps a plain borrowed `i32`.
#[test]
fn a_retained_descriptor_loads_with_its_kind_in_the_retention() {
    let contracts = load(
        "extern fn set_fd(s: ptr<mut, u8>, fd: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(fd);
    ensures normal resource_kind(fd, descriptor);
    ensures normal resource_retained_by(fd, s);
    ensures normal resource_return_none();
};",
    )
    .expect("loads");
    assert!(contracts.contract("set_fd").is_none());
    let set_fd = contracts.retaining_contract("set_fd").expect("retaining");
    assert_eq!(
        set_fd.retentions,
        [Retention {
            retained: 1,
            holder: RetentionHolder::Parameter { index: 0 },
            guard: None,
            descriptor: true,
        }]
    );
    assert!(set_fd.contract.parameter_kinds.is_empty());
    assert_eq!(
        set_fd.contract.parameters[1],
        ResourceParameterMode::Borrowed
    );
    check_source_assumptions(&contracts).expect("the retained texts reload to the same tables");
}

/// Card FQ-34: every other descriptor retention rejects the whole module: a
/// retained `i32` without its kind, a kind other than `descriptor`, a
/// descriptor kind on a non-`i32`, a guard, an `i32` holder, a descriptor
/// that is not borrowed, and a borrowed descriptor kind nobody retains.
#[test]
fn every_malformed_descriptor_retention_rejects_the_whole_module() {
    let cases = [
        // No kind: an `i32` is not a pointer to retain.
        (
            "fd: i32",
            "ensures normal resource_borrowed(fd);",
            "resource_retained_by(fd, s)",
        ),
        // A pointer kind on an `i32`.
        (
            "fd: i32",
            "ensures normal resource_borrowed(fd); ensures normal resource_kind(fd, stream);",
            "resource_retained_by(fd, s)",
        ),
        // A descriptor kind on a pointer.
        (
            "fd: ptr<mut, u8>",
            "ensures normal resource_borrowed(fd); ensures normal resource_kind(fd, descriptor);",
            "resource_retained_by(fd, s)",
        ),
        // A guard on a retained descriptor.
        (
            "fd: i32, k: i32",
            "ensures normal resource_borrowed(fd); ensures normal resource_borrowed(k); \
             ensures normal resource_kind(fd, descriptor);",
            "resource_retained_by(fd, s) when k == 1",
        ),
        // A descriptor holds nothing.
        (
            "fd: i32",
            "ensures normal resource_borrowed(fd); ensures normal resource_kind(fd, descriptor);",
            "resource_retained_by(s, fd)",
        ),
        // The retained descriptor stays the caller's: borrowed.
        (
            "fd: i32",
            "ensures normal resource_released(fd, valid); ensures normal resource_kind(fd, descriptor);",
            "resource_retained_by(fd, s)",
        ),
        // A borrowed descriptor kind nobody retains is still refused.
        (
            "fd: i32, t: ptr<const, u8>",
            "ensures normal resource_borrowed(fd); ensures normal resource_borrowed(t); \
             ensures normal resource_kind(fd, descriptor);",
            "resource_retained_by(t, s)",
        ),
    ];
    for (parameters, modes, clause) in cases {
        let text = format!(
            "extern fn set_fd(s: ptr<mut, u8>, {parameters}) -> i32
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    {modes}
    ensures normal {clause};
    ensures normal resource_return_none();
}};"
        );
        assert!(load(&text).is_err(), "{clause} with {modes}");
    }
}

/// Card U1 (§C04.14.2 nullable-result retention): plain
/// `resource_retained_by(x, result)` requires `resource_return_owned(nonnull)`;
/// explicit `resource_retained_by(x, result, nullable)` requires
/// `resource_return_owned(nullable)`; mismatched nullability, non-`result`
/// holders with `nullable`, and non-owned return modes all reject.
#[test]
fn result_holder_admits_explicit_nullable_and_rejects_mismatches() {
    for (name, retain_clause, return_clauses, expected_nullable) in [
        (
            "make_nonnull",
            "ensures normal resource_retained_by(owner, result);",
            "ensures normal resource_return_owned(nonnull);",
            false,
        ),
        (
            "make_nullable",
            "ensures normal resource_retained_by(owner, result, nullable);",
            "ensures normal resource_return_owned(nullable);",
            true,
        ),
        (
            "make_nullable_ref",
            "ensures normal resource_retained_by(owner, result, nullable);",
            "ensures normal resource_return_owned(nullable);\n    ensures normal resource_return_kind(reference);",
            true,
        ),
    ] {
        let text = format!(
            "extern fn {name}(owner: ptr<mut, u8>) -> ptr<mut, u8>
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(owner);
    {retain_clause}
    {return_clauses}
}};"
        );
        let contracts = load(&text).unwrap_or_else(|e| panic!("{name} should load: {e}"));
        assert!(contracts.contract(name).is_none());
        let retaining = contracts.retaining_contract(name).expect("retaining");
        assert_eq!(
            retaining.retentions,
            [Retention {
                retained: 0,
                holder: RetentionHolder::Result {
                    nullable: expected_nullable,
                },
                guard: None,
                descriptor: false,
            }]
        );
        check_source_assumptions(&contracts).expect("reloads cleanly");
    }

    // Mismatched nullability, non-`result` holders with `nullable`, unknown
    // 3rd qualifiers, and non-owned return modes must all reject.
    let rejected = [
        // Plain `result` holder beside `resource_return_owned(nullable)`.
        (
            "owner: ptr<mut, u8>",
            "ptr<mut, u8>",
            "ensures normal resource_borrowed(owner);",
            "ensures normal resource_retained_by(owner, result);",
            "ensures normal resource_return_owned(nullable);",
        ),
        // Nullable `result` holder beside `resource_return_owned(nonnull)`.
        (
            "owner: ptr<mut, u8>",
            "ptr<mut, u8>",
            "ensures normal resource_borrowed(owner);",
            "ensures normal resource_retained_by(owner, result, nullable);",
            "ensures normal resource_return_owned(nonnull);",
        ),
        // `nullable` qualifier on a parameter holder.
        (
            "owner: ptr<mut, u8>, h: ptr<mut, u8>",
            "unit",
            "ensures normal resource_borrowed(owner); ensures normal resource_borrowed(h);",
            "ensures normal resource_retained_by(owner, h, nullable);",
            "ensures normal resource_return_none();",
        ),
        // `nullable` qualifier on `global`.
        (
            "owner: ptr<mut, u8>",
            "unit",
            "ensures normal resource_borrowed(owner);",
            "ensures normal resource_retained_by(owner, global, nullable);",
            "ensures normal resource_return_none();",
        ),
        // Invalid 3rd qualifier `nonnull`.
        (
            "owner: ptr<mut, u8>",
            "ptr<mut, u8>",
            "ensures normal resource_borrowed(owner);",
            "ensures normal resource_retained_by(owner, result, nonnull);",
            "ensures normal resource_return_owned(nonnull);",
        ),
        // Non-owned return modes with `result, nullable`.
        (
            "owner: ptr<mut, u8>",
            "unit",
            "ensures normal resource_borrowed(owner);",
            "ensures normal resource_retained_by(owner, result, nullable);",
            "ensures normal resource_return_none();",
        ),
        (
            "owner: ptr<mut, u8>",
            "ptr<mut, u8>",
            "ensures normal resource_borrowed(owner);",
            "ensures normal resource_retained_by(owner, result, nullable);",
            "ensures normal resource_return_alias(owner, nullable);",
        ),
        (
            "owner: ptr<mut, u8>",
            "ptr<mut, u8>",
            "ensures normal resource_borrowed(owner);",
            "ensures normal resource_retained_by(owner, result, nullable);",
            "ensures normal resource_return_borrowed_from(owner, nullable);",
        ),
        (
            "owner: ptr<mut, u8>",
            "ptr<mut, u8>",
            "ensures normal resource_borrowed(owner);",
            "ensures normal resource_retained_by(owner, result, nullable);",
            "ensures normal resource_return_interior(owner, nullable);",
        ),
        (
            "owner: ptr<mut, u8>, buf: ptr<mut, u8>",
            "ptr<mut, u8>",
            "ensures normal resource_borrowed(owner); ensures normal resource_owned(buf, nullable);",
            "ensures normal resource_retained_by(owner, result, nullable);",
            "ensures normal resource_return_reallocated(buf, nullable);",
        ),
    ];
    for (params, ret_ty, param_clauses, retain_clause, ret_clause) in rejected {
        let text = format!(
            "extern fn bad({params}) -> {ret_ty}
contract {{
    requires resource_contract_v1;
    {param_clauses}
    {retain_clause}
    {ret_clause}
}};"
        );
        assert!(
            load(&text).is_err(),
            "must reject `{retain_clause}` with `{ret_clause}`"
        );
    }
}
