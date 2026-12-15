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

//! Card **FQ-22** (follow-up K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC), gateway
//! rule 68a: a formal declared through a pointer typedef to a scalar has the
//! scalar element its pointer spelling has.
//!
//! The lexical declaration reader ([`crate::typed_field_access`]) records one
//! element answer per name (W43-INDIRECT-ACCESS-GENERAL's `ScalarElement`):
//! `SCALAR * name` is a pointer to a scalar element. It read a formal's
//! element from its specifier list alone, and the shared classifier answers a
//! pointer typedef (`typedef char *cfl_sds_t;`) unresolved, so the formal
//! `cfl_sds_t description` had no element where `char *description` has one.
//! Every consumer of that answer (the index traversal of W43, the subscript
//! and arithmetic readers, the typed roots) then decided the two spellings
//! differently: `metric_escape` (`cmt_encode_prometheus.c:80`) kept an
//! unresolved-identity report its `char *` twin does not.
//!
//! C11 6.7.8p3 makes a typedef name a synonym for the type it names. Where
//! **every** typedef declaration of `A` in the unit is exactly
//! `typedef SPEC * A;` with one `SPEC` (rule 68's table,
//! [`crate::pointer_typedef_member`]), a formal declared exactly `A NAME`
//! (the specifier list is the alias alone: no qualifier, no storage class, no
//! `*`, no array) has type `SPEC *`. When `SPEC` resolves to a scalar it
//! therefore gets the element `SPEC * NAME` gets, and nothing else changes:
//! the declared type of the formal is `Opaque` under both spellings already,
//! so the element answer is the only fact in which they differed.
//!
//! Refused (the formal keeps no element, exactly as before): a disagreeing or
//! non-single-pointer typedef, a qualified or storage-classed formal
//! (`const A NAME` is `SPEC * const NAME`, which the spelled reader also
//! refuses), a pointer to the alias (`A * NAME`), an array of it, and a
//! `void`, record, union or unresolved pointee. A block-scope local is not
//! read under this rule (follow-up K4-TYPEDEF-POINTER-LOCAL-ELEMENT). The
//! Lean model is `QCore.PointerTypedefFormal`.

/// Rule 68a's decision: (every declaration of the typedef agrees on one
/// single-pointer shape, the formal is spelled exactly by the alias with no
/// declarator syntax, the pointee resolves to a scalar) -> the formal has the
/// scalar element its pointer spelling has.
pub(crate) fn formal_scalar_element(
    agreeing: bool,
    plain_formal: bool,
    scalar_pointee: bool,
) -> bool {
    agreeing && plain_formal && scalar_pointee
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typed_field_access::{
        DeclaredType, FunctionTypes, PointerKind, ScalarElement, TypedAccessModel,
    };
    use std::collections::BTreeSet;

    /// Fixtures are written with every token separated by a space. The answer
    /// for `name`: (element, pointer kind, declared type).
    fn read(
        unit: &str,
        parameters: &str,
        body: &str,
        name: &str,
    ) -> (
        Option<ScalarElement>,
        Option<PointerKind>,
        Option<DeclaredType>,
    ) {
        let unit_texts: Vec<&str> = unit.split_ascii_whitespace().collect();
        let model = TypedAccessModel::read(&unit_texts);
        let parameter_texts: Vec<&str> = parameters.split_ascii_whitespace().collect();
        let body_texts: Vec<&str> = body.split_ascii_whitespace().collect();
        let types = FunctionTypes::read(&model, &parameter_texts, &body_texts, &BTreeSet::new());
        (
            types.scalar_element(name),
            types.pointer_kind(name),
            types.declared_type(name).cloned(),
        )
    }

    const SDS: &str = "typedef char * x_sds_t ;";

    #[test]
    fn an_agreeing_scalar_alias_formal_is_its_pointer_spelling() {
        let alias = read(SDS, "char * * buf , x_sds_t d", "int i ;", "d");
        let spelled = read(SDS, "char * * buf , char * d", "int i ;", "d");
        assert_eq!(alias.0, Some(ScalarElement::Pointer));
        assert_eq!(alias, spelled);
        // A const pointee in the typedef is `const char *`, read alike.
        let unit = "typedef const char * x_cstr_t ;";
        assert_eq!(
            read(unit, "x_cstr_t d", "", "d"),
            read(unit, "const char * d", "", "d")
        );
        // A typedef'd scalar pointee (`typedef unsigned char u8 ; u8 *`).
        let unit = "typedef unsigned char u8 ; typedef u8 * x_buf_t ;";
        assert_eq!(
            read(unit, "x_buf_t d", "", "d").0,
            Some(ScalarElement::Pointer)
        );
    }

    #[test]
    fn a_qualified_starred_or_array_formal_reads_nothing_new() {
        // `const x_sds_t d` is `char * const d`, which the spelled reader
        // refuses too; `register` is refused here as well (conservative).
        assert_eq!(read(SDS, "const x_sds_t d", "", "d").0, None);
        assert_eq!(read(SDS, "x_sds_t const d", "", "d").0, None);
        assert_eq!(read(SDS, "register x_sds_t d", "", "d").0, None);
        // A pointer to the alias is a pointer to a pointer.
        assert_eq!(read(SDS, "x_sds_t * d", "", "d").0, None);
        assert_eq!(read(SDS, "x_sds_t d [ ]", "", "d").0, None);
    }

    #[test]
    fn a_disagreeing_or_non_scalar_alias_reads_nothing_new() {
        let unit = "typedef char * a_t ; typedef int * a_t ;";
        assert_eq!(read(unit, "a_t d", "", "d").0, None);
        let unit = "typedef void * v_t ;";
        assert_eq!(read(unit, "v_t d", "", "d").0, None);
        let unit = "struct s { int v ; } ; typedef struct s * s_t ;";
        assert_eq!(read(unit, "s_t d", "", "d").0, None);
        let unit = "typedef union u { int v ; } * u_t ;";
        assert_eq!(read(unit, "u_t d", "", "d").0, None);
        let unit = "typedef unknown_t * k_t ;";
        assert_eq!(read(unit, "k_t d", "", "d").0, None);
        let unit = "typedef char * * pp_t ;";
        assert_eq!(read(unit, "pp_t d", "", "d").0, None);
        let unit = "typedef char * const c_t ;";
        assert_eq!(read(unit, "c_t d", "", "d").0, None);
        let unit = "typedef volatile char * vol_t ;";
        assert_eq!(read(unit, "vol_t d", "", "d").0, None);
        // An undeclared name.
        assert_eq!(read("", "nope_t d", "", "d").0, None);
    }

    #[test]
    fn a_local_is_not_read_under_this_rule() {
        // Follow-up K4-TYPEDEF-POINTER-LOCAL-ELEMENT.
        assert_eq!(read(SDS, "void", "x_sds_t d ;", "d").0, None);
    }

    /// The shared `decision-vectors/1` rows (`QCore.PointerTypedefFormal`).
    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/pointer_typedef_formal.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "formal_scalar_element",
            |row| {
                formal_scalar_element(
                    row.bool("agreeing"),
                    row.bool("plain_formal"),
                    row.bool("scalar_pointee"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 8);
        harness.finish();
    }
}
