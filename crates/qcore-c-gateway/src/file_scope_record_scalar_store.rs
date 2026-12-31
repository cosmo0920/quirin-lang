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

//! Card **K6-FILE-SCOPE-RECORD-SCALAR-STORE** (gateway rule 12j amended under
//! rule 11h (3)-(4)): scalar stores into a non-union, non-volatile, non-atomic
//! scalar member (or scalar array-member element) of a file-scope or
//! block-scope `static` record object.
//!
//! ## The rule ([`decide`])
//!
//! Asked only after rule 12j's automatic-storage table refused, for a store
//! place whose:
//!
//! 1. **Shape**: the first step is `.`, every step is `.` or `[]`, and no
//!    pointer hop occurred (`!seen_hop`, so every `[]` is an
//!    `ArrayToPointerDecay` of an array member, never a pointer dereference);
//! 2. **Storage**: the root is a file-scope `VarDecl` ([`RecordStorage::FileScope`])
//!    or a block-scope `static`/`extern` `VarDecl` with no thread-local
//!    specifier ([`RecordStorage::BlockStatic`]);
//! 3. **Access**: the access is [`StoreAccess::ScalarStore`] (a store into a
//!    non-pointer, non-aggregate, non-address-of scalar member or scalar array
//!    element);
//! 4. **No union**: neither the root nor any member step on the path is a
//!    `union`;
//! 5. **No `volatile` / `_Atomic`**: neither the root, nor any intermediate
//!    sub-object, nor the destination member/element carries `volatile` or
//!    `_Atomic`;
//! 6. **Custody-free RHS value**: the stored value carries no tracked identity
//!    (no tracked pointer, no tracked descriptor, no uncontracted call, and no
//!    cast hiding a pointer or place).
//!
//! Under rule 11h (3)-(4), such a store changes no binding of the resource
//! projection and escapes no tracked identity. Pointer-member stores,
//! descriptor values, tracked-identity RHS expressions, `volatile`/`_Atomic`
//! members, unions, and pointer hops remain strictly refused fail-closed.
//!
//! The Lean model is `QCore.FileScopeRecordScalarStore`.

use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// The root record object's storage, read from its Clang declaration inside
/// the enclosing `FunctionDecl`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecordStorage {
    /// Not declared inside this function: a file-scope `VarDecl` (static
    /// storage duration, C11 6.2.4p3).
    FileScope,
    /// A block-scope `VarDecl` of this function with `storageClass == "static"`
    /// or `"extern"` and no thread-local specifier (C11 6.2.4p3).
    BlockStatic,
    /// A block-scope automatic `VarDecl` or `ParmVarDecl` (decided by rule
    /// 12j's automatic-storage table, not this rule).
    Automatic,
    /// A block-scope `register`, `_Thread_local`, or other specified
    /// declaration (or missing declaration context: fail-closed).
    OtherSpecified,
}

impl RecordStorage {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::FileScope => "file-scope",
            Self::BlockStatic => "block-static",
            Self::Automatic => "automatic",
            Self::OtherSpecified => "other-specified",
        }
    }
}

/// What the access does with the record-object place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StoreAccess {
    /// A store into a non-pointer scalar (arithmetic or enumeration) member or
    /// scalar array-member element.
    ScalarStore,
    /// A read of a scalar member.
    ScalarRead,
    /// A pointer-valued store or read, an address `&PLACE`, or a whole
    /// aggregate read or store.
    Other,
}

impl StoreAccess {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::ScalarStore => "scalar-store",
            Self::ScalarRead => "scalar-read",
            Self::Other => "other",
        }
    }
}

/// The rule's answer (`QCore.FileScopeRecordScalarStore.Decision`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Admit,
    /// A pointer hop (`->`, `*`, or pointer `[]`) or non-`.` root step.
    Shape,
    /// The root is not a file-scope or block-scope static-duration record.
    Storage,
    /// Not a scalar store.
    Access,
    /// A union root or union member step.
    Union,
    /// A `volatile` or `_Atomic` root, intermediate, or destination.
    Qualifier,
    /// The stored RHS value carries a tracked identity or descriptor.
    Identity,
}

impl Decision {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Admit => "admit",
            Self::Shape => "shape",
            Self::Storage => "storage",
            Self::Access => "access",
            Self::Union => "union",
            Self::Qualifier => "qualifier",
            Self::Identity => "identity",
        }
    }
}

/// `QCore.FileScopeRecordScalarStore.decide`: pure decision over the six
/// premises.
pub(crate) fn decide(
    no_hop_member_path: bool,
    storage: RecordStorage,
    access: StoreAccess,
    no_union: bool,
    no_volatile_or_atomic: bool,
    custody_free_value: bool,
) -> Decision {
    if !no_hop_member_path {
        Decision::Shape
    } else if !matches!(
        storage,
        RecordStorage::FileScope | RecordStorage::BlockStatic
    ) {
        Decision::Storage
    } else if access != StoreAccess::ScalarStore {
        Decision::Access
    } else if !no_union {
        Decision::Union
    } else if !no_volatile_or_atomic {
        Decision::Qualifier
    } else if !custody_free_value {
        Decision::Identity
    } else {
        Decision::Admit
    }
}

/// The storage of declaration `decl` (a Clang declaration id) as `function` (a
/// `FunctionDecl` node) declares it.
pub(crate) fn record_storage(function: &Value, decl: &str) -> RecordStorage {
    let mut found = None;
    visit(function, &mut |node| {
        if found.is_none()
            && matches!(kind(node), "ParmVarDecl" | "VarDecl")
            && node["id"].as_str() == Some(decl)
        {
            found = Some(
                match (kind(node), node["storageClass"].as_str(), node.get("tls")) {
                    ("ParmVarDecl", None, None) | ("VarDecl", None, None) => {
                        RecordStorage::Automatic
                    }
                    ("VarDecl", Some("static" | "extern"), None) => RecordStorage::BlockStatic,
                    _ => RecordStorage::OtherSpecified,
                },
            );
        }
    });
    found.unwrap_or(RecordStorage::FileScope)
}

fn visit(node: &Value, f: &mut impl FnMut(&Value)) {
    f(node);
    for child in children(node) {
        visit(child, f);
    }
}

/// Parity only: record the decision as a `typed-place` place row.
pub(crate) fn record(
    decisions: Option<&crate::consultation_decisions::Decisions>,
    root: &str,
    storage: RecordStorage,
    access: StoreAccess,
    decision: Decision,
) {
    let Some(decisions) = decisions else {
        return;
    };
    decisions.place(|| {
        serde_json::json!({
            "rule": "12j-static-store",
            "file_scope_record_scalar_store": {
                "name": root,
                "storage": storage.code(),
                "access": access.code(),
            },
            "admitted": decision == Decision::Admit,
            "refusal": (decision != Decision::Admit).then(|| decision.code()),
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decide_admits_iff_all_six_premises_hold() {
        for shape in [false, true] {
            for storage in [
                RecordStorage::FileScope,
                RecordStorage::BlockStatic,
                RecordStorage::Automatic,
                RecordStorage::OtherSpecified,
            ] {
                for access in [
                    StoreAccess::ScalarStore,
                    StoreAccess::ScalarRead,
                    StoreAccess::Other,
                ] {
                    for no_union in [false, true] {
                        for no_qual in [false, true] {
                            for custody_free in [false, true] {
                                let d = decide(
                                    shape,
                                    storage,
                                    access,
                                    no_union,
                                    no_qual,
                                    custody_free,
                                );
                                let expected_admit = shape
                                    && matches!(
                                        storage,
                                        RecordStorage::FileScope | RecordStorage::BlockStatic
                                    )
                                    && access == StoreAccess::ScalarStore
                                    && no_union
                                    && no_qual
                                    && custody_free;
                                assert_eq!(
                                    d == Decision::Admit,
                                    expected_admit,
                                    "({shape}, {storage:?}, {access:?}, {no_union}, {no_qual}, {custody_free}) => {d:?}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn record_storage_classifies_declarations() {
        let function = serde_json::json!({
            "kind": "FunctionDecl",
            "inner": [
                {"kind": "ParmVarDecl", "id": "0x1", "name": "p"},
                {"kind": "CompoundStmt", "inner": [
                    {"kind": "DeclStmt", "inner": [
                        {"kind": "VarDecl", "id": "0x2", "name": "a"},
                        {"kind": "VarDecl", "id": "0x3", "name": "s", "storageClass": "static"},
                        {"kind": "VarDecl", "id": "0x4", "name": "e", "storageClass": "extern"},
                        {"kind": "VarDecl", "id": "0x5", "name": "r", "storageClass": "register"},
                        {"kind": "VarDecl", "id": "0x6", "name": "t", "tls": "static"}
                    ]}
                ]}
            ]
        });
        assert_eq!(record_storage(&function, "0x1"), RecordStorage::Automatic);
        assert_eq!(record_storage(&function, "0x2"), RecordStorage::Automatic);
        assert_eq!(record_storage(&function, "0x3"), RecordStorage::BlockStatic);
        assert_eq!(record_storage(&function, "0x4"), RecordStorage::BlockStatic);
        assert_eq!(
            record_storage(&function, "0x5"),
            RecordStorage::OtherSpecified
        );
        assert_eq!(
            record_storage(&function, "0x6"),
            RecordStorage::OtherSpecified
        );
        assert_eq!(record_storage(&function, "0x9"), RecordStorage::FileScope);
    }
}
