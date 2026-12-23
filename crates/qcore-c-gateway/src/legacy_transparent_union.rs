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

//! Card **W43-LIBC-ABI-READER-SHAPES** (gateway rule 12u, amended): a
//! parameter whose type is a GNU transparent union of object pointers is
//! read as that pointer, from Clang's AST for the analysed unit.
//!
//! # The shape
//!
//! Under `__USE_GNU` glibc's `<sys/socket.h>` spells the address parameter
//! of `bind`, `connect`, `sendto` (`__CONST_SOCKADDR_ARG`) and of `accept`,
//! `accept4`, `getsockname`, `getpeername`, `recvfrom` (`__SOCKADDR_ARG`) as
//!
//! ```c
//! typedef union { const struct sockaddr *__restrict __sockaddr__; … }
//!   __CONST_SOCKADDR_ARG __attribute__ ((__transparent_union__));
//! ```
//!
//! A parameter of a transparent union type accepts an argument of any member
//! type, and the argument is passed "using the calling conventions of the
//! first member of the transparent union, not the calling conventions of the
//! union itself" (GCC manual, Common Type Attributes, `transparent_union`;
//! Clang implements the same attribute). When every member is a pointer to an
//! object type with one pointee qualification, the parameter is therefore,
//! for this vocabulary's opaque projection, exactly the pointer the earlier
//! reader already spells: `ptr<const, u8>` for a `const` pointee,
//! `ptr<mut, u8>` for an unqualified one. Without `__USE_GNU` glibc spells
//! the same parameter as that pointer directly, and the reader reads it.
//!
//! # Where the facts come from
//!
//! Never from the typedef's name, and never from the token stream alone: the
//! lexical reader only nominates an untagged `typedef union { … } NAME
//! __attribute__((__transparent_union__))` at a parameter position
//! ([`project`]), and Clang's AST for the analysed unit decides
//! ([`facts_of`]): the `TypedefDecl` named exactly `NAME`, the one untagged,
//! complete `RecordDecl` it owns (`tagUsed: union`), a `TransparentUnionAttr`
//! on it (Clang attaches the attribute to the record and drops it when the
//! union does not qualify), and every `FieldDecl`'s type as Clang prints it.
//! A member is admitted only when that type is exactly
//! `[const ](struct|union) TAG *[restrict]`: a pointer to a record type,
//! complete or incomplete, whose pointee is at most `const`-qualified and
//! whose pointer object is at most `restrict`-qualified (a parameter-object
//! qualifier, C11 6.7.6.3p15). Anything else refuses: a scalar, `void *`, a
//! function pointer, a pointer to pointer, a `volatile` pointee, a member
//! spelled through a typedef name, members of different pointee
//! qualification, no member, a second record or attribute, no transparent
//! attribute, a typedef Clang does not show exactly once, a failed launch,
//! and every reading outside [`super::declared_abi`]'s two-phase read. A
//! result never projects: a function returns the union itself, not a
//! pointer.
//!
//! `QCore.TransparentUnionReader` is the Lean model of the admission
//! predicate; faithful extraction of Clang's AST is trust boundary 28's
//! premise.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// One member's type, as far as the admission reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemberType {
    /// A pointer to a record type; `const_pointee` when the pointee is
    /// `const`-qualified.
    RecordPointer { const_pointee: bool },
    /// Anything else Clang printed.
    Other,
}

/// What Clang's AST states about one union typedef.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UnionFacts {
    /// The owned record is an untagged, complete `union`.
    pub(crate) union: bool,
    /// The record carries exactly one `TransparentUnionAttr`.
    pub(crate) transparent: bool,
    /// Every member, in declaration order.
    pub(crate) members: Vec<MemberType>,
}

/// The pointer projection a transparent union's facts establish, or `None`.
#[must_use]
pub(crate) fn projection_of(facts: &UnionFacts) -> Option<&'static str> {
    if !facts.union || !facts.transparent {
        return None;
    }
    let mut constness = None;
    for member in &facts.members {
        let MemberType::RecordPointer { const_pointee } = *member else {
            return None;
        };
        match constness {
            None => constness = Some(const_pointee),
            Some(seen) if seen == const_pointee => {}
            Some(_) => return None,
        }
    }
    match constness? {
        true => Some("ptr<const, u8>"),
        false => Some("ptr<mut, u8>"),
    }
}

/// Read one member type as Clang prints it (`const struct sockaddr
/// *restrict`): exactly `[const ](struct|union) TAG *[restrict]`.
#[must_use]
pub(crate) fn member_type(printed: &str) -> MemberType {
    let spaced = printed.replace('*', " * ");
    let words = spaced.split_whitespace().collect::<Vec<_>>();
    let (const_pointee, rest) = match words.split_first() {
        Some((&"const", rest)) => (true, rest),
        _ => (false, words.as_slice()),
    };
    let rest = match rest {
        [head @ .., "restrict"] => head,
        whole => whole,
    };
    match rest {
        ["struct" | "union", tag, "*"] if is_identifier(tag) => {
            MemberType::RecordPointer { const_pointee }
        }
        _ => MemberType::Other,
    }
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// Read Clang's facts for the typedef `name` out of the declarations its
/// name filter returned. `None` when the typedef or its record is not shown
/// exactly once, or the record is not one this reading recognises.
#[must_use]
pub(crate) fn facts_of(declarations: &[Value], name: &str) -> Option<UnionFacts> {
    let mut typedefs = declarations
        .iter()
        .filter(|node| kind(node) == "TypedefDecl" && node["name"].as_str() == Some(name));
    let typedef = typedefs.next()?;
    if typedefs.next().is_some() {
        return None;
    }
    let [elaborated] = children(typedef) else {
        return None;
    };
    if kind(elaborated) != "ElaboratedType" {
        return None;
    }
    let owned = &elaborated["ownedTagDecl"];
    if owned["kind"].as_str() != Some("RecordDecl") {
        return None;
    }
    let record_id = owned["id"].as_str()?;
    let mut records = declarations
        .iter()
        .filter(|node| kind(node) == "RecordDecl" && node["id"].as_str() == Some(record_id));
    let record = records.next()?;
    if records.next().is_some() {
        return None;
    }
    let union = record["tagUsed"].as_str() == Some("union")
        && record["completeDefinition"].as_bool() == Some(true)
        && record["name"].as_str().is_none_or(str::is_empty);
    let mut attributes = 0usize;
    let mut members = Vec::new();
    for child in children(record) {
        match kind(child) {
            "TransparentUnionAttr" => attributes += 1,
            "FieldDecl" => members.push(match child["type"]["qualType"].as_str() {
                Some(printed) if child["type"].get("desugaredQualType").is_none() => {
                    member_type(printed)
                }
                _ => MemberType::Other,
            }),
            // A member's `struct TAG *` that first names TAG declares the
            // (incomplete) tag there, and Clang lists that declaration
            // inside the union: glibc's `__SOCKADDR_ARG`, whose tags
            // `sockaddr_at` … are named nowhere earlier. Only such a bare
            // declaration is stepped over; a definition refuses.
            "RecordDecl" if is_bare_tag_declaration(child) => {}
            _ => return None,
        }
    }
    Some(UnionFacts {
        union,
        transparent: attributes == 1,
        members,
    })
}

/// A named `struct`/`union` declaration with no definition and no children.
fn is_bare_tag_declaration(node: &Value) -> bool {
    matches!(node["tagUsed"].as_str(), Some("struct" | "union"))
        && node["name"].as_str().is_some_and(is_identifier)
        && node["completeDefinition"].as_bool() != Some(true)
        && children(node).is_empty()
}

enum Oracle {
    /// The first reading: record every nominated typedef name, answer none.
    Collect(BTreeSet<String>),
    /// The second reading: Clang's answer per name.
    Answer(BTreeMap<String, Option<&'static str>>),
}

thread_local! {
    static ORACLE: RefCell<Option<Oracle>> = const { RefCell::new(None) };
}

/// Card UNIT-CFG-BUILD-REUSE: whether no oracle is installed.
pub(crate) fn idle() -> bool {
    ORACLE.with(|cell| cell.borrow().is_none())
}

/// Restores the enclosing oracle (normally none) even on unwinding.
struct Restore(Option<Oracle>);

impl Drop for Restore {
    fn drop(&mut self) {
        ORACLE.with(|cell| {
            cell.replace(self.0.take());
        });
    }
}

/// The lexical reader's question, at a parameter position only: the pointer
/// projection of the transparent union typedef `name`, `None` to refuse.
pub(crate) fn project(name: &str) -> Option<&'static str> {
    ORACLE.with(|cell| match cell.borrow_mut().as_mut()? {
        Oracle::Collect(seen) => {
            seen.insert(name.to_owned());
            None
        }
        Oracle::Answer(answers) => answers.get(name).copied().flatten(),
    })
}

/// Run `read` with an oracle that records every nominated name and answers
/// none of them.
pub(crate) fn collecting<T>(read: impl FnOnce() -> T) -> (T, BTreeSet<String>) {
    let previous = ORACLE.with(|cell| cell.replace(Some(Oracle::Collect(BTreeSet::new()))));
    let restore = Restore(previous);
    let value = read();
    let seen = ORACLE.with(|cell| match cell.borrow_mut().take() {
        Some(Oracle::Collect(seen)) => seen,
        _ => BTreeSet::new(),
    });
    drop(restore);
    (value, seen)
}

/// Run `read` with Clang's answers for the names [`collecting`] found.
pub(crate) fn answering<T>(
    answers: BTreeMap<String, Option<&'static str>>,
    read: impl FnOnce() -> T,
) -> T {
    let previous = ORACLE.with(|cell| cell.replace(Some(Oracle::Answer(answers))));
    let _restore = Restore(previous);
    read()
}

/// Ask Clang, over the analysed unit, for every name's projection: one
/// name-filtered AST read per name (Clang's launch cache answers a repeat).
/// A failed launch, or no analysed source, answers `None`.
#[must_use]
pub(crate) fn query(names: &BTreeSet<String>) -> BTreeMap<String, Option<&'static str>> {
    names
        .iter()
        .map(|name| {
            let projection = crate::typed_access_path::analysed_unit_declarations(name)
                .and_then(|declarations| facts_of(&declarations, name))
                .as_ref()
                .and_then(projection_of);
            (name.clone(), projection)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONST_PTR: MemberType = MemberType::RecordPointer {
        const_pointee: true,
    };
    const MUT_PTR: MemberType = MemberType::RecordPointer {
        const_pointee: false,
    };

    fn facts(union: bool, transparent: bool, members: &[MemberType]) -> UnionFacts {
        UnionFacts {
            union,
            transparent,
            members: members.to_vec(),
        }
    }

    // The rows of `QCore.TransparentUnionReader.vectors`, in its order.
    #[test]
    fn the_admission_matches_the_lean_vectors_row_for_row() {
        let rows: [(UnionFacts, Option<&str>); 9] = [
            // 1. glibc's __CONST_SOCKADDR_ARG.
            (
                facts(true, true, &[CONST_PTR, CONST_PTR, CONST_PTR]),
                Some("ptr<const, u8>"),
            ),
            // 2. glibc's __SOCKADDR_ARG.
            (facts(true, true, &[MUT_PTR, MUT_PTR]), Some("ptr<mut, u8>")),
            // 3. One member.
            (facts(true, true, &[MUT_PTR]), Some("ptr<mut, u8>")),
            // 4. Mixed pointee qualification.
            (facts(true, true, &[CONST_PTR, MUT_PTR]), None),
            // 5. A non-pointer member.
            (facts(true, true, &[MUT_PTR, MemberType::Other]), None),
            // 6. No transparent attribute.
            (facts(true, false, &[CONST_PTR, CONST_PTR]), None),
            // 7. Not a union.
            (facts(false, true, &[CONST_PTR]), None),
            // 8. No member.
            (facts(true, true, &[]), None),
            // 9. Only a non-pointer member.
            (facts(true, true, &[MemberType::Other]), None),
        ];
        for (index, (facts, expected)) in rows.iter().enumerate() {
            assert_eq!(projection_of(facts), *expected, "row {}", index + 1);
        }
    }

    #[test]
    fn only_a_pointer_to_a_record_with_at_most_const_and_restrict_is_read() {
        assert_eq!(member_type("const struct sockaddr *restrict"), CONST_PTR);
        assert_eq!(member_type("struct sockaddr *restrict"), MUT_PTR);
        assert_eq!(member_type("struct sockaddr *"), MUT_PTR);
        assert_eq!(member_type("const union u *"), CONST_PTR);
        for other in [
            "int",
            "void *",
            "const void *",
            "char *",
            "struct sockaddr",
            "struct sockaddr **",
            "volatile struct sockaddr *",
            "const volatile struct sockaddr *",
            "struct sockaddr *const",
            "struct sockaddr *volatile",
            "sockaddr_t *",
            "enum e *",
            "int (*)(void)",
            "struct (unnamed struct at x.c:1:9) *",
            "const const struct s *",
            "struct s *restrict restrict",
        ] {
            assert_eq!(member_type(other), MemberType::Other, "{other}");
        }
    }

    fn record(id: &str, inner: Value) -> Value {
        serde_json::json!({
            "id": id, "kind": "RecordDecl", "tagUsed": "union",
            "completeDefinition": true, "inner": inner,
        })
    }

    fn typedef(name: &str, record_id: &str) -> Value {
        serde_json::json!({
            "id": "0xt", "kind": "TypedefDecl", "name": name,
            "inner": [{
                "id": "0xe", "kind": "ElaboratedType",
                "ownedTagDecl": {"id": record_id, "kind": "RecordDecl", "name": ""},
                "inner": [{"id": "0xr", "kind": "RecordType", "decl": {"id": record_id}}],
            }],
        })
    }

    fn field(name: &str, printed: &str) -> Value {
        serde_json::json!({"kind": "FieldDecl", "name": name, "type": {"qualType": printed}})
    }

    #[test]
    fn clang_facts_are_read_by_exact_name_and_owned_record() {
        let attribute = serde_json::json!({"kind": "TransparentUnionAttr"});
        let declarations = vec![
            record(
                "0x1",
                serde_json::json!([
                    attribute,
                    field("a", "const struct sockaddr *restrict"),
                    field("b", "const struct sockaddr_in *restrict"),
                ]),
            ),
            typedef("__CONST_SOCKADDR_ARG", "0x1"),
            record(
                "0x2",
                serde_json::json!([attribute, field("a", "struct sockaddr *restrict")]),
            ),
            typedef("__SOCKADDR_ARG", "0x2"),
        ];
        let read = |name| {
            facts_of(&declarations, name)
                .as_ref()
                .and_then(projection_of)
        };
        assert_eq!(read("__CONST_SOCKADDR_ARG"), Some("ptr<const, u8>"));
        assert_eq!(read("__SOCKADDR_ARG"), Some("ptr<mut, u8>"));
        assert_eq!(read("SOCKADDR_ARG"), None);
        // A member spelled through a typedef (Clang adds a desugared type).
        let sugared = vec![
            record(
                "0x3",
                serde_json::json!([attribute, {
                    "kind": "FieldDecl", "name": "a",
                    "type": {"qualType": "sa_t", "desugaredQualType": "struct sockaddr *"},
                }]),
            ),
            typedef("u_t", "0x3"),
        ];
        assert_eq!(
            facts_of(&sugared, "u_t").as_ref().and_then(projection_of),
            None
        );
        // Any other child (a second attribute kind, a nested record) refuses.
        let nested = vec![
            record(
                "0x4",
                serde_json::json!([attribute, {"kind": "AlignedAttr"}, field("a", "struct s *")]),
            ),
            typedef("v_t", "0x4"),
        ];
        assert_eq!(facts_of(&nested, "v_t"), None);
        // A bare tag declaration a member introduces is stepped over; a
        // definition is not.
        let introduced = vec![
            record(
                "0x6",
                serde_json::json!([
                    attribute,
                    field("a", "struct sa *restrict"),
                    {"kind": "RecordDecl", "name": "sa_at", "tagUsed": "struct"},
                    field("b", "struct sa_at *restrict"),
                ]),
            ),
            typedef("x_t", "0x6"),
        ];
        assert_eq!(
            facts_of(&introduced, "x_t")
                .as_ref()
                .and_then(projection_of),
            Some("ptr<mut, u8>")
        );
        let defined = vec![
            record(
                "0x7",
                serde_json::json!([
                    attribute,
                    {"kind": "RecordDecl", "name": "s", "tagUsed": "struct",
                     "completeDefinition": true},
                    field("a", "struct s *"),
                ]),
            ),
            typedef("y_t", "0x7"),
        ];
        assert_eq!(facts_of(&defined, "y_t"), None);
        // Two typedefs of one name refuse.
        let twice = vec![
            record(
                "0x5",
                serde_json::json!([attribute, field("a", "struct s *")]),
            ),
            typedef("w_t", "0x5"),
            typedef("w_t", "0x5"),
        ];
        assert_eq!(facts_of(&twice, "w_t"), None);
    }

    #[test]
    fn no_oracle_refuses_and_the_collection_answers_none() {
        assert_eq!(project("u_t"), None);
        let ((), seen) = collecting(|| assert_eq!(project("u_t"), None));
        assert_eq!(seen, BTreeSet::from(["u_t".to_owned()]));
        let answers = BTreeMap::from([("u_t".to_owned(), Some("ptr<mut, u8>"))]);
        answering(answers, || {
            assert_eq!(project("u_t"), Some("ptr<mut, u8>"));
            assert_eq!(project("v_t"), None);
        });
        assert_eq!(project("u_t"), None);
    }
}
