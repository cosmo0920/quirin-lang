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

//! Card **FQ-22** (follow-up K4-TYPEDEF-POINTER-FORMAL-ARITHMETIC) and
//! **K4-TYPEDEF-POINTER-LOCAL-ELEMENT**, gateway rule 68a: a formal or
//! block-scope local declared through an agreeing pointer typedef to a scalar
//! or struct has the element / declared type its pointer spelling has.
//!
//! The lexical declaration reader ([`crate::typed_field_access`]) records one
//! element answer per name (W43-INDIRECT-ACCESS-GENERAL's `ScalarElement`) and
//! one declared type (`DeclaredType`). Originally it read both from the
//! specifier list and declarator alone, and the shared classifier answers a
//! pointer typedef (`typedef char *cfl_sds_t;`, `typedef struct s *s_t;`)
//! unresolved.
//!
//! C11 6.7.8p3 makes a typedef name a synonym for the type it names. Where
//! **every** typedef declaration of `A` in the unit is exactly
//! `typedef SPEC * A;` with one `SPEC` (rule 68's table,
//! [`crate::pointer_typedef_member`]), a formal or block-scope local declared
//! exactly `A NAME` (the specifier list is the alias alone: no qualifier, no
//! storage class, no `*`, no array) has type `SPEC *`:
//! - when `SPEC` resolves to a scalar, it gets `ScalarElement::Pointer` (and
//!   `DeclaredType::Opaque`, matching `SPEC * NAME`);
//! - when `SPEC` resolves to a struct record `struct T`, it gets
//!   `DeclaredType::RecordPointer(T)` (and no `ScalarElement`, matching
//!   `struct T * NAME`).
//!
//! Refused (strictly fail-closed, keeping `None` / `Opaque`): a disagreeing or
//! non-single-pointer typedef (double pointer, `* const`, `volatile`,
//! function-pointer, array or anonymous-aggregate typedef), a qualified or
//! storage-classed declaration (`const A NAME`, `static A NAME`,
//! `register A NAME`), a pointer to the alias (`A * NAME`), an array of it,
//! and a `void`, union or unresolved pointee. The Lean model is
//! `QCore.PointerTypedefFormal`.

/// Rule 68a's scalar-element decision: (every declaration of the typedef agrees
/// on one single-pointer shape, the formal or local is spelled exactly by the
/// alias with no declarator syntax, the pointee resolves to a scalar) -> the
/// declaration has `ScalarElement::Pointer`, matching `SPEC * NAME`.
pub(crate) fn formal_scalar_element(
    agreeing: bool,
    plain_formal: bool,
    scalar_pointee: bool,
) -> bool {
    agreeing && plain_formal && scalar_pointee
}

/// Rule 68a extension (`K4-TYPEDEF-POINTER-LOCAL-ELEMENT`): (every declaration
/// of the typedef agrees on one single-pointer shape, the formal or local is
/// spelled exactly by the alias with no declarator syntax, the pointee resolves
/// to a struct record) -> the declaration has `DeclaredType::RecordPointer`,
/// matching `struct T * NAME`.
pub(crate) fn alias_record_pointer(agreeing: bool, plain_decl: bool, record_pointee: bool) -> bool {
    agreeing && plain_decl && record_pointee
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
    fn a_scalar_alias_local_is_its_pointer_spelling() {
        // Card K4-TYPEDEF-POINTER-LOCAL-ELEMENT: a block-scope local spelled
        // through an agreeing scalar pointer typedef reads identically to
        // `SPEC * name`.
        let alias = read(SDS, "void", "x_sds_t d ;", "d");
        let spelled = read(SDS, "void", "char * d ;", "d");
        assert_eq!(alias.0, Some(ScalarElement::Pointer));
        assert_eq!(alias.1, Some(PointerKind::Scalar));
        assert_eq!(alias.2, Some(DeclaredType::Opaque));
        assert_eq!(alias, spelled);
        // Qualified, storage-classed, starred, or array locals remain refused.
        assert_eq!(read(SDS, "void", "const x_sds_t d ;", "d").0, None);
        assert_eq!(read(SDS, "void", "static x_sds_t d ;", "d").0, None);
        assert_eq!(read(SDS, "void", "register x_sds_t d ;", "d").0, None);
        assert_eq!(read(SDS, "void", "x_sds_t * d ;", "d").0, None);
        assert_eq!(read(SDS, "void", "x_sds_t d [ 4 ] ;", "d").0, None);
    }

    #[test]
    fn an_agreeing_struct_alias_formal_and_local_are_their_pointer_spelling() {
        let unit = "struct s { int v ; } ; typedef struct s * s_t ;";
        // Formal: `s_t p` == `struct s * p`.
        let formal_alias = read(unit, "s_t p", "", "p");
        let formal_spelled = read(unit, "struct s * p", "", "p");
        assert_eq!(formal_alias.0, None);
        assert_eq!(formal_alias.1, Some(PointerKind::Record));
        assert_eq!(
            formal_alias.2,
            Some(DeclaredType::RecordPointer("s".into()))
        );
        assert_eq!(formal_alias, formal_spelled);
        // Block-scope local: `s_t p ;` == `struct s * p ;`.
        let local_alias = read(unit, "void", "s_t p ;", "p");
        let local_spelled = read(unit, "void", "struct s * p ;", "p");
        assert_eq!(local_alias.0, None);
        assert_eq!(local_alias.1, Some(PointerKind::Record));
        assert_eq!(local_alias.2, Some(DeclaredType::RecordPointer("s".into())));
        assert_eq!(local_alias, local_spelled);
        // Const pointee in the typedef (`typedef const struct s * cs_t ;`).
        let const_unit = "struct s { int v ; } ; typedef const struct s * cs_t ;";
        assert_eq!(
            read(const_unit, "cs_t p", "", "p"),
            read(const_unit, "const struct s * p", "", "p")
        );
        assert_eq!(
            read(const_unit, "void", "cs_t p ;", "p"),
            read(const_unit, "void", "const struct s * p ;", "p")
        );
        // Typedef'd struct pointee (`typedef struct s s_alias ; typedef s_alias * sa_t ;`).
        let chained_unit =
            "struct s { int v ; } ; typedef struct s s_alias ; typedef s_alias * sa_t ;";
        assert_eq!(
            read(chained_unit, "sa_t p", "", "p"),
            read(chained_unit, "struct s * p", "", "p")
        );
        assert_eq!(
            read(chained_unit, "void", "sa_t p ;", "p"),
            read(chained_unit, "void", "struct s * p ;", "p")
        );
    }

    #[test]
    fn non_struct_opaque_function_pointer_or_qualified_alias_stays_opaque() {
        let struct_unit = "struct s { int v ; } ; typedef struct s * s_t ;";
        // Qualified, storage-classed, starred, or array formals and locals.
        for params in [
            "const s_t p",
            "s_t const p",
            "register s_t p",
            "s_t * p",
            "s_t p [ ]",
        ] {
            assert_eq!(
                read(struct_unit, params, "", "p").2,
                Some(DeclaredType::Opaque),
                "formal `{params}`"
            );
        }
        for body in [
            "const s_t p ;",
            "static s_t p ;",
            "register s_t p ;",
            "s_t * p ;",
            "s_t p [ 4 ] ;",
        ] {
            assert_eq!(
                read(struct_unit, "void", body, "p").2,
                Some(DeclaredType::Opaque),
                "local `{body}`"
            );
        }
        // Disagreeing struct typedef, void, union, unresolved, function pointer,
        // double pointer, `* const`, `volatile`, anonymous struct.
        for (unit, name) in [
            (
                "struct s { int v ; } ; struct t { int v ; } ; typedef struct s * a_t ; typedef struct t * a_t ;",
                "a_t",
            ),
            ("typedef void * v_t ;", "v_t"),
            ("union u { int v ; } ; typedef union u * u_t ;", "u_t"),
            ("typedef unknown_t * k_t ;", "k_t"),
            ("typedef int ( * fn_t ) ( void ) ;", "fn_t"),
            ("struct s { int v ; } ; typedef struct s * * pp_t ;", "pp_t"),
            (
                "struct s { int v ; } ; typedef struct s * const cp_t ;",
                "cp_t",
            ),
            (
                "struct s { int v ; } ; typedef volatile struct s * vp_t ;",
                "vp_t",
            ),
            ("typedef struct { int v ; } * anon_t ;", "anon_t"),
        ] {
            assert_eq!(
                read(unit, &format!("{name} p"), "", "p").2,
                Some(DeclaredType::Opaque),
                "formal `{unit}`"
            );
            assert_eq!(
                read(unit, "void", &format!("{name} p ;"), "p").2,
                Some(DeclaredType::Opaque),
                "local `{unit}`"
            );
        }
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
        let record_rows = harness.assert_table(
            "alias_record_pointer",
            |row| {
                alias_record_pointer(
                    row.bool("agreeing"),
                    row.bool("plain_decl"),
                    row.bool("record_pointee"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(record_rows.len(), 8);
        harness.finish();
    }

    #[test]
    fn end_to_end_struct_and_local_pointer_typedefs_match_direct_spelling() {
        use crate::legacy_c::{
            C11TranslationUnit, UnrestrictedLegacyResult, analyze_unrestricted_c11,
            check_legacy_safety_certificate,
        };
        use qcore_contract::contract_loader::load_resource_contract_sources;
        use std::collections::BTreeMap;

        if crate::clang_command().is_err() {
            return;
        }
        let contracts_src = "\
module contract;\n\
extern fn x_len(s: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_alloc() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1;\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_cat(b: ptr<mut, ptr<mut, u8>>, s: ptr<const, u8>, n: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(b);\n\
           ensures normal resource_borrowed(s); ensures normal resource_borrowed(n);\n\
           ensures normal resource_slot_moved(b, nullable);\n\
           ensures normal resource_return_none(); };\n";
        let contracts = load_resource_contract_sources(&BTreeMap::from([(
            "k4_local_element.qv".to_owned(),
            contracts_src.to_owned(),
        )]))
        .expect("contracts load");

        // `__SIZE_TYPE__` keeps `usize` readable on both LP64 Linux and LLP64 Windows.
        let decls = "\
typedef __SIZE_TYPE__ x_size;\n\
x_size x_len(const char *s);\n\
void *x_alloc(void);\n\
void x_free(void *p);\n\
void x_cat(char **b, const char *s, int n);\n\
typedef char *x_sds_t;\n\
struct x_node { int count; char *buf; };\n\
typedef struct x_node *x_node_t;\n\
typedef void *x_opaque_t;\n\
union x_u { int a; char *p; };\n\
typedef union x_u *x_union_t;\n\
typedef int (*x_fn_t)(void);\n";

        let run = |body: &str| -> &'static str {
            let source = format!("{decls}\n{body}");
            let result = analyze_unrestricted_c11(
                &C11TranslationUnit {
                    source: &source,
                    ..Default::default()
                },
                "w",
                &contracts,
            )
            .unwrap_or_else(|e| panic!("Clang rejected fixture: {e:?}\n{source}"));
            match &result {
                UnrestrictedLegacyResult::Safe(cert) => {
                    check_legacy_safety_certificate(cert).expect("certificate rechecks");
                    "Safe"
                }
                UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
                UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
            }
        };

        // 1. Struct pointer typedef formal (bound base member store): matches `struct x_node *p`.
        let formal_struct_typedef = run("void w(x_node_t p) { p->count = 1; x_free(p); }");
        let formal_struct_spelled = run("void w(struct x_node *p) { p->count = 1; x_free(p); }");
        assert_eq!(formal_struct_typedef, "Safe");
        assert_eq!(formal_struct_typedef, formal_struct_spelled);

        // 2. Struct pointer typedef block-scope local (owned local member store): matches `struct x_node *p`.
        let local_struct_typedef = run(
            "void w(void) { x_node_t p = x_alloc(); if (!p) return; p->count = 1; x_free(p); }",
        );
        let local_struct_spelled = run(
            "void w(void) { struct x_node *p = x_alloc(); if (!p) return; p->count = 1; x_free(p); }",
        );
        assert_eq!(local_struct_typedef, "Safe");
        assert_eq!(local_struct_typedef, local_struct_spelled);

        // 3. Scalar pointer typedef block-scope local: subscript + arithmetic matches `char *d`.
        let local_scalar_typedef = run(
            "void w(char **buf) { x_sds_t d = x_alloc(); if (!d) return; \
             if (d[0] == 'a') { x_cat(buf, d + 1, 1); } x_free(d); }",
        );
        let local_scalar_spelled =
            run("void w(char **buf) { char *d = x_alloc(); if (!d) return; \
             if (d[0] == 'a') { x_cat(buf, d + 1, 1); } x_free(d); }");
        assert_eq!(local_scalar_typedef, local_scalar_spelled);

        // 4. Negative controls: qualified scalar pointer typedef stays fail-closed (Unknown).
        let qualified_scalar_formal = run(
            "void w(char **buf, const x_sds_t d) { int i; x_size len; len = x_len(d); \
             for (i = 0; i < len; i++) { switch (d[i]) { \
               default: x_cat(buf, d + i, 1); break; } } }",
        );
        assert_eq!(qualified_scalar_formal, "Unknown");

        // 5. Negative controls: union pointer typedef matches `union x_u *` and stays fail-closed (Unknown) on overlapping member write.
        let union_formal = run("void w(x_union_t u) { u->p = x_alloc(); u->a = 1; x_free(u->p); }");
        assert_eq!(union_formal, "Unknown");
        assert_eq!(
            union_formal,
            run("void w(union x_u *u) { u->p = x_alloc(); u->a = 1; x_free(u->p); }")
        );

        // 6. Negative controls: function-pointer typedef formal stays fail-closed (Unknown) when called.
        let fn_ptr_formal =
            run("int w(x_fn_t cb) { char *q = x_alloc(); int v = cb(); x_free(q); return v; }");
        assert_eq!(fn_ptr_formal, "Unknown");

        // 7. Negative controls: opaque `void *` typedef matches `void *`.
        let opaque_local =
            run("void w(x_opaque_t p) { char *q = x_alloc(); x_len((const char *)p); x_free(q); }");
        assert_eq!(
            opaque_local,
            run("void w(void *p) { char *q = x_alloc(); x_len((const char *)p); x_free(q); }")
        );

        // 8. Check n02_typedef_local_copy_of_formal parity with its `char *d = f;` spelling.
        let n02_typedef = run(
            "void w(char **buf, char *f) { x_sds_t d = f; int i; x_size len; len = x_len(d); \
             for (i = 0; i < len; i++) { switch (d[i]) { \
               default: x_cat(buf, d + i, 1); break; } } }",
        );
        let n02_spelled = run(
            "void w(char **buf, char *f) { char *d = f; int i; x_size len; len = x_len(d); \
             for (i = 0; i < len; i++) { switch (d[i]) { \
               default: x_cat(buf, d + i, 1); break; } } }",
        );
        assert_eq!(n02_typedef, n02_spelled);
        assert_eq!(n02_typedef, "Unknown");
    }
}
