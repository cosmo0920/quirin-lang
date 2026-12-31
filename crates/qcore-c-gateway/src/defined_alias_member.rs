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

//! Card **W44-CALL-RESULT-INDIRECT-DESTINATION**, gateway rule 68b: a record
//! member declared `A * NAME`, where the alias `A` is a typedef that defines
//! its aggregate, is one pointer member for the aggregate store (O04-B08).
//!
//! `r = alloc(); r->list = copy(s); return r;` was refused at the store when
//! `list` is declared `list_t *list` and `list_t` is
//! `typedef struct list_s { ... } list_t;` (or a union, an enum, or a forward
//! and a defining declaration of one struct). The shared declaration reader
//! deliberately answers `Opaque` for such an alias, so the member joined none
//! of the classes the store reads, while `struct list_s *list` was linked.
//!
//! The store's premise is only that the member holds **exactly one pointer
//! value**, so that a store replaces one identity. That needs the alias to
//! name an object type with no pointer level (C11 6.7.8p3), not what the
//! object holds. The member's class is read only by
//! [`crate::aggregate_store::admitted_field`]; the shared classifier and every
//! other consumer keep their answers. The pointee is not named, so a store of
//! a variable still refuses (no declared type to match), and what is new is a
//! contracted call's result, the null constant, a null test and a member read
//! at a call position, each under B08's own flow premises.
//!
//! Refused: an alias of a pointer, function or array type, disagreeing
//! declarations, an undeclared name, a second `*`, an array and a
//! `volatile`/`_Atomic` member. The Lean model is `QCore.DefinedAliasMember`.

/// Rule 68b's decision: (the alias names an object type with no pointer
/// level, the member declarator is exactly one `*` and no array, no rejecting
/// qualifier) -> the member holds exactly one pointer value.
pub(crate) fn single_pointer_member(object_alias: bool, one_star: bool, plain: bool) -> bool {
    object_alias && one_star && plain
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typed_field_access::TypedAccessModel;

    /// (rule 68b's class, the shared single-pointer class) of `r.f`, with
    /// every token of the unit separated by a space.
    fn read(unit: &str) -> (bool, bool) {
        let texts: Vec<&str> = unit.split_ascii_whitespace().collect();
        let model = TypedAccessModel::read(&texts);
        (
            model.defined_alias_pointer_field("r", "f"),
            model.single_pointer_field("r", "f"),
        )
    }

    #[test]
    fn a_member_through_a_defining_alias_is_one_pointer() {
        // Anonymous struct and union defining aliases stay Opaque in the
        // shared classifier and join `defined_alias_pointer_fields` only.
        for unit in [
            "typedef struct { int n ; } l_t ; struct r { l_t * f ; } ;",
            "typedef union l { int n ; void * p ; } l_t ; struct r { l_t * f ; } ;",
        ] {
            assert_eq!(read(unit), (true, false), "{unit}");
        }
        // Card W44-CHAIN-TYPEDEF-ROOT: a tagged defining-typedef `struct`
        // (including `const`, chained aliases, and forward+defining pairs)
        // resolves directly in the shared classifier to `Record(l)`, so
        // `l_t * f` joins the shared `single_pointer_fields` class (matching
        // `struct l * f`).
        for unit in [
            "typedef struct l { int n ; } l_t ; struct r { l_t * f ; } ;",
            "typedef struct l { int n ; } l_t ; struct r { const l_t * f ; } ;",
            "typedef struct l { int n ; } l_t ; typedef l_t m_t ; struct r { m_t * f ; } ;",
            "typedef struct l l_t ; typedef struct l { int n ; } l_t ; struct r { l_t * f ; } ;",
        ] {
            assert_eq!(read(unit), (false, true), "{unit}");
        }
        // Card AG1-POINTER-TYPEDEF-MEMBER: a pointer to a defining-typedef
        // `enum` now also joins the shared single-pointer class (matching
        // `enum l * f`), while remaining in `defined_alias_pointer_fields`.
        assert_eq!(
            read("typedef enum l { A , B } l_t ; struct r { l_t * f ; } ;"),
            (true, true)
        );
    }

    #[test]
    fn every_other_member_reads_nothing_new() {
        for unit in [
            // A pointer to a pointer, an array, a qualified member.
            "typedef struct l { int n ; } l_t ; struct r { l_t * * f ; } ;",
            "typedef struct l { int n ; } l_t ; struct r { l_t * f [ 2 ] ; } ;",
            "typedef struct l { int n ; } l_t ; struct r { l_t f ; } ;",
            "typedef struct l { int n ; } l_t ; struct r { volatile l_t * f ; } ;",
            "typedef struct l { int n ; } l_t ; struct r { l_t * volatile f ; } ;",
            // An alias of a pointer, a function or an array type.
            "typedef struct l { int n ; } * l_t ; struct r { l_t * f ; } ;",
            "typedef int l_t ( int ) ; struct r { l_t * f ; } ;",
            "typedef int l_t [ 4 ] ; struct r { l_t * f ; } ;",
            // Disagreeing declarations, and no declaration.
            "typedef struct l { int n ; } l_t ; typedef union u { int n ; } l_t ; \
             struct r { l_t * f ; } ;",
            "struct r { l_t * f ; } ;",
            // The record itself: a union, two definitions.
            "typedef struct l { int n ; } l_t ; union r { l_t * f ; } ;",
            "typedef struct l { int n ; } l_t ; struct r { l_t * f ; } ; struct r { l_t * f ; } ;",
        ] {
            assert_eq!(read(unit), (false, false), "{unit}");
        }
        // The spelled forms keep the shared class alone.
        for unit in [
            "struct l { int n ; } ; struct r { struct l * f ; } ;",
            "typedef struct l l_t ; struct l { int n ; } ; struct r { l_t * f ; } ;",
        ] {
            assert_eq!(read(unit), (false, true), "{unit}");
        }
    }

    /// The shared `decision-vectors/1` rows (`QCore.DefinedAliasMember`).
    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/defined_alias_member.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "single_pointer_member",
            |row| {
                single_pointer_member(
                    row.bool("object_alias"),
                    row.bool("one_star"),
                    row.bool("plain"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 8);
        harness.finish();
    }
}
