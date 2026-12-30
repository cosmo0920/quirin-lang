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

//! Card OUT-SLOT-CALL-WRITE-ALIASING (rule 11r(8)).
//!
//! A call whose actual may designate caller memory poisons every bound
//! sanctioned out slot: `*buf = data; memcpy(size, &n, sizeof n);` no longer
//! validates its out slot, because `size` may designate the caller's pointer
//! object (or a byte of it) and a `Borrowed` mode states no write frame. The
//! slot then reads `Ambiguous` at the exit, the W4 `Out` summary, the rule
//! 11r(6)/(7) class and the per-class row do not validate, and the function's
//! row is its uncontracted one. Excluded: scalars, null, string literals,
//! pointers to `const`, the address of a pointer-free local, and the slot a
//! callee's `Out` position itself writes. A slot not yet bound stays
//! unwritten.
//!
//! Every test asserts each function's status, complete diagnostic vector and
//! carried premises. The fixtures use a generic `x_*` surface whose
//! `x_memcpy`, `x_memmove` and `x_memset` have the C library's prototypes:
//! `Safe` here is `Safe` over synthetic trusted test assumptions and promotes
//! nothing.
//!
//! Cards **MAY-ALIAS-SCALAR-POINTEE** and **SCALAR-POINTEE-COMBINED** (rule 5f)
//! add `unknown_alias:READ/RELEASED` to the expectations below where a scalar
//! pointer is read after a release of another that may denote its object. Each
//! verdict is the one it had, on the diagnostics it had.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const FRAME_PREMISE: &str = "P-BORROW-FRAME for out slots: a bodiless callee called with no \
    actual that may designate caller memory writes no caller object and returns no pointer \
    through which one may be written";

const PREMISE: &str = "effective-type: a non-character integer or enumeration store through \
                       another out formal does not modify a pointer out slot (C11 6.5p7)";

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_memcpy(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(s); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn x_memmove(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(s); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn x_memset(d: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(c); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn x_down(ch: ptr<mut, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(ch);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_make(out: ptr<mut, ptr<mut, u8>>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_out(out, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_make_sized(out: ptr<mut, ptr<mut, u8>>, n: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_out(out, nonnull);\n\
           ensures normal resource_borrowed(n); ensures normal resource_return_none(); };\n\
extern fn x_obj_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };\n\
extern fn x_obj_new_in(q: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(q);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_obj_peek(q: u32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(q);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_obj_destroy(o: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(o, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_obj_destroy_with(o: ptr<mut, u8>, c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(o, nullable);\n\
           ensures normal resource_borrowed(c); ensures normal resource_return_none(); };\n\
extern fn x_obj_use(o: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(o);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_obj_attach(o: ptr<mut, u8>, c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(o);\n\
           ensures normal resource_borrowed(c); ensures normal resource_return_none(); };\n\
extern fn x_obj_fill(o: ptr<mut, u8>, s: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(o);\n\
           ensures normal resource_borrowed(s); ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n); void x_free(void *p); \
void *x_memcpy(void *d, const void *s, __SIZE_TYPE__ n); \
void *x_memmove(void *d, const void *s, __SIZE_TYPE__ n); \
void *x_memset(void *d, int c, __SIZE_TYPE__ n); \
typedef unsigned long x_size_t; \
struct x_chunk { char *data; x_size_t len; }; \
int x_down(struct x_chunk *ch); \
void x_make(char **out); void x_make_sized(char **out, x_size_t *n); \
struct x_obj { char *p; int n; }; \
struct x_obj *x_obj_new(void); struct x_obj *x_obj_new_in(char *q); \
struct x_obj *x_obj_peek(unsigned int q); void x_obj_destroy(struct x_obj *o); \
void x_obj_destroy_with(struct x_obj *o, char *c); void x_obj_use(struct x_obj *o); \
void x_obj_kill(struct x_obj *o); void x_obj_attach(struct x_obj *o, char *c); \
void x_obj_fill(struct x_obj *o, const char *s);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "out_slot_call_write_aliasing.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent out-slot call-write test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}"),
    }
}

type Outcome = (String, Vec<String>, Vec<String>);

/// Every function's status, sorted diagnostics and carried premise names.
fn outcomes(body: &str) -> BTreeMap<String, Outcome> {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    program(&result)
        .functions
        .iter()
        .map(|(name, function)| {
            let mut keys = function
                .diagnostics
                .iter()
                .map(|diagnostic| key(&diagnostic.kind))
                .collect::<Vec<_>>();
            keys.sort();
            keys.dedup();
            let premises = function
                .rule_obligations
                .premises
                .iter()
                .map(|carriage| format!("{}:{}", carriage.rule, carriage.name))
                .collect::<Vec<_>>();
            (
                name.clone(),
                (format!("{:?}", function.status), keys, premises),
            )
        })
        .collect()
}

fn expect(label: &str, body: &str, expected: &[(&str, Outcome)]) {
    if !clang_available() {
        return;
    }
    let measured = outcomes(body);
    let expected = expected
        .iter()
        .map(|(name, outcome)| ((*name).to_owned(), outcome.clone()))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(measured, expected, "{label}\n{body}");
}

fn safe() -> Outcome {
    ("Safe".to_owned(), Vec::new(), Vec::new())
}

/// `Safe` under rule 11ra's stated premise: the slot is kept across a call of
/// a function whose body the unit does not show (card
/// OUT-SLOT-CALL-GLOBAL-REACH-PREMISE-LISTING).
fn framed() -> Outcome {
    (
        "Safe".to_owned(),
        Vec::new(),
        vec![format!("11ra:{FRAME_PREMISE}")],
    )
}

fn premised() -> Outcome {
    (
        "Safe".to_owned(),
        Vec::new(),
        vec![format!("11r:{PREMISE}")],
    )
}

/// The callee's row when its out slot no longer validates: the uncontracted
/// reading of the store.
fn refused(slot: &str) -> Outcome {
    (
        "Unknown".to_owned(),
        vec![format!(
            "unsupported:store through `*{slot}` without an out-parameter contract"
        )],
        Vec::new(),
    )
}

/// A caller testing an uncontracted callee's code.
fn caller_refused(variable: &str) -> Outcome {
    (
        "Unknown".to_owned(),
        vec![
            format!("unknown_alias:{variable}"),
            "unsupported:call to uncontracted function `r` in branch condition".to_owned(),
        ],
        Vec::new(),
    )
}

const CALLER: &str = "int w(void) {\n char *b;\n x_size_t m;\n if (r(&b, &m) != 0) return -1;\n \
                      x_free(b);\n return 0;\n }";

fn slot_then(call: &str) -> String {
    format!(
        "static int r(char **buf, x_size_t *size) {{\n char *data = x_alloc(8);\n x_size_t n = 8;\n \
         if (!data) {{\n return -1;\n }} *buf = data;\n {call}\n return 0;\n }} {CALLER}"
    )
}

// -- A copy, a move or a fill through a second formal now refuses -------------

#[test]
fn a_memcpy_into_the_second_formal_poisons_the_slot() {
    expect(
        "`x_memcpy(size, &n, sizeof n)` after the slot: `size` may designate `*buf`",
        &slot_then("x_memcpy(size, &n, sizeof n);"),
        &[("r", refused("buf")), ("w", caller_refused("b"))],
    );
}

#[test]
fn a_memmove_into_the_second_formal_poisons_the_slot() {
    expect(
        "`x_memmove(size, &n, sizeof n)` after the slot",
        &slot_then("x_memmove(size, &n, sizeof n);"),
        &[("r", refused("buf")), ("w", caller_refused("b"))],
    );
}

#[test]
fn a_memset_of_the_second_formal_poisons_the_slot() {
    expect(
        "`x_memset(size, 0, sizeof *size)` after the slot",
        &slot_then("x_memset(size, 0, sizeof *size);"),
        &[("r", refused("buf")), ("w", caller_refused("b"))],
    );
}

#[test]
fn a_bodied_callee_writing_through_its_parameter_poisons_the_slot() {
    // `put`'s validated summary is all `Borrowed`; its body writes `*p`.
    expect(
        "`put(size)` after the slot, `put` storing through its formal",
        &format!(
            "static void put(x_size_t *p) {{\n *p = 8;\n }} {}",
            slot_then("put(size);")
        ),
        &[
            ("put", safe()),
            ("r", refused("buf")),
            ("w", caller_refused("b")),
        ],
    );
}

#[test]
fn the_chunkio_file_content_copy_shape_refuses() {
    // cio_file_content_copy: `cio_chunk_down(ch)` after both stores.
    expect(
        "`*out_buf = buf; *out_size = size; if (set_down) x_down(ch);`",
        "static int r(struct x_chunk *ch, void **out_buf, x_size_t *out_size, int set_down) {\n \
         char *buf;\n x_size_t size;\n size = ch->len;\n buf = x_alloc(size + 1);\n \
         if (!buf) {\n return -1;\n } x_memcpy(buf, ch->data, size);\n buf[size] = 0;\n \
         *out_buf = buf;\n *out_size = size;\n if (set_down) {\n x_down(ch);\n }\n return 0;\n } \
         int w(struct x_chunk *ch) {\n void *b;\n x_size_t n;\n \
         if (r(ch, &b, &n, 1) != 0) return -1;\n x_free(b);\n return 0;\n }",
        &[
            ("r", fixed(refused("out_buf"))),
            ("w", fixed(caller_refused("b"))),
        ],
    );
}

/// Card FB-CHUNK-LIFECYCLE (rule 90): every call passes `set_down` as `1`,
/// so the row also lists the premise; the refusals are unchanged.
fn fixed(mut outcome: Outcome) -> Outcome {
    outcome.2.push("90:static-call-sites-closed".to_owned());
    outcome
}

#[test]
fn a_member_or_a_pointer_local_reaches_the_slot() {
    expect(
        "`x_memset(ch->data, 0, 1)` after the slot: a pointer read from caller memory",
        "static int r(struct x_chunk *ch, char **buf) {\n char *data = x_alloc(8);\n \
         if (!data) {\n return -1;\n } *buf = data;\n x_memset(ch->data, 0, 1);\n return 0;\n } \
         int w(struct x_chunk *ch) {\n char *b;\n if (r(ch, &b) != 0) return -1;\n x_free(b);\n \
         return 0;\n }",
        &[("r", refused("buf")), ("w", caller_refused("b"))],
    );
    expect(
        "`x_memset(p, 0, 1)`, `p` a local copy of a formal",
        "static int r(struct x_chunk *ch, char **buf) {\n char *data = x_alloc(8);\n \
         char *p = ch->data;\n if (!data) {\n return -1;\n } *buf = data;\n x_memset(p, 0, 1);\n \
         return 0;\n } \
         int w(struct x_chunk *ch) {\n char *b;\n if (r(ch, &b) != 0) return -1;\n x_free(b);\n \
         return 0;\n }",
        &[("r", refused("buf")), ("w", caller_refused("b"))],
    );
}

// -- What is unchanged ----------------------------------------------------------

#[test]
fn a_const_pointer_actual_is_unchanged() {
    // `size` reaches `x_memcpy` only at its `const void *` source position;
    // the destination is a pointer-free local array.
    expect(
        "`x_memcpy(tmp, size, sizeof *size)` after the slot",
        &slot_then("char tmp[16];\n x_memcpy(tmp, size, sizeof *size);"),
        &[("r", framed()), ("w", framed())],
    );
}

#[test]
fn distinct_local_actuals_are_unchanged() {
    expect(
        "`x_memset(&n, …)` and `x_memcpy(&k, &n, …)` after the slot",
        &slot_then("x_size_t k;\n x_memset(&n, 0, sizeof n);\n x_memcpy(&k, &n, sizeof n);"),
        &[("r", framed()), ("w", framed())],
    );
}

#[test]
fn a_call_before_the_slot_store_is_unchanged() {
    expect(
        "`x_memset(size, …)` before `*buf = data`: the store binds the slot after it",
        "static int r(char **buf, x_size_t *size) {\n char *data = x_alloc(8);\n \
         if (!data) {\n return -1;\n } x_memset(size, 0, sizeof *size);\n *buf = data;\n \
         return 0;\n } int w(void) {\n char *b;\n x_size_t m;\n if (r(&b, &m) != 0) return -1;\n \
         x_free(b);\n return 0;\n }",
        &[("r", safe()), ("w", safe())],
    );
}

#[test]
fn an_unwritten_class_keeps_its_slot_across_a_call() {
    // On `-1` the slot was never bound: a `Borrowed` write passes no custody
    // into it, and the caller reads `b` as untracked on that class anyway.
    expect(
        "`x_down(ch)` on the failure path, before any slot store",
        "static int r(struct x_chunk *ch, char **buf) {\n char *data = x_alloc(8);\n \
         if (!data) {\n x_down(ch);\n return -1;\n } *buf = data;\n return 0;\n } \
         int w(struct x_chunk *ch) {\n char *b;\n if (r(ch, &b) != 0) return -1;\n x_free(b);\n \
         return 0;\n }",
        &[("r", safe()), ("w", safe())],
    );
}

const TWO_SLOT_CALLER: &str = "int w(void) {\n char *p;\n char *q;\n x_size_t k;\n \
                               if (r(&p, &q, &k) != 0) return -1;\n x_free(p);\n x_free(q);\n \
                               return 0;\n }";

#[test]
fn a_callee_contract_stating_the_written_object_is_unchanged() {
    // `x_make`'s `Out` position states that it writes `t` (`&t` is a pointer
    // local's address, which would otherwise reach): `*a` keeps its binding.
    expect(
        "`*a = d; x_make(&t); *b = t;`",
        &format!(
            "static int r(char **a, char **b, x_size_t *n) {{\n char *d = x_alloc(8);\n char *t;\n \
             if (!d) return -1;\n *a = d;\n x_make(&t);\n *b = t;\n return 0;\n }} {TWO_SLOT_CALLER}"
        ),
        &[("r", framed()), ("w", framed())],
    );
}

#[test]
fn a_stated_out_position_beside_a_reaching_one_poisons_the_slot() {
    // `x_make_sized` states it writes `t`; its `Borrowed` `n`, a formal, may
    // still designate `*a`.
    expect(
        "`*a = d; x_make_sized(&t, n); *b = t;`",
        &format!(
            "static int r(char **a, char **b, x_size_t *n) {{\n char *d = x_alloc(8);\n char *t;\n \
             if (!d) return -1;\n *a = d;\n x_make_sized(&t, n);\n *b = t;\n return 0;\n }} \
             {TWO_SLOT_CALLER}"
        ),
        &[
            (
                "r",
                (
                    "Unknown".to_owned(),
                    vec![
                        "unsupported:store through `*a` without an out-parameter contract"
                            .to_owned(),
                        "unsupported:store through `*b` without an out-parameter contract"
                            .to_owned(),
                    ],
                    Vec::new(),
                ),
            ),
            (
                "w",
                (
                    "Unknown".to_owned(),
                    vec![
                        "unknown_alias:p".to_owned(),
                        "unknown_alias:q".to_owned(),
                        "unknown_alias:q/p".to_owned(),
                        "unsupported:call to uncontracted function `r` in branch condition"
                            .to_owned(),
                    ],
                    Vec::new(),
                ),
            ),
        ],
    );
}

#[test]
fn the_effective_type_premise_still_spares_a_typed_store_only() {
    // The read-file shape keeps its premise; a copy beside it refuses.
    expect(
        "`*buf = data; *size = 8;` certifies under the premise",
        &slot_then("*size = 8;"),
        &[("r", premised()), ("w", premised())],
    );
    expect(
        "`*size = 8; x_memset(size, 0, 1);`: the call is never spared",
        &slot_then("*size = 8;\n x_memset(size, 0, 1);"),
        &[("r", refused("buf")), ("w", caller_refused("b"))],
    );
}

// -- Card OUT-SLOT-CALL-WRITE-FRESH-OBJECT -----------------------------------------
//
// Rule 11r(9): a call releasing a clean fresh local of the frame, after the
// slot is bound, keeps the slot. The object comes from a contracted owned
// heap result whose actuals carry no address, and no step of the frame gives
// it one. At base 431700364 every shape below refused (commit 51d63bcb9).

mod fresh_object {
    use super::*;

    /// `r` allocates `data`, then runs `prelude`, binds `*buf`, then runs
    /// `call`; `w` passes a local array as `name`.
    fn fresh(prelude: &str, call: &str) -> String {
        format!(
            "static int r(char **buf, char *name) {{\n char *data = x_alloc(8);\n \
             if (!data) {{\n return -1;\n }}\n {prelude}\n *buf = data;\n {call}\n return 0;\n }} \
             int w(void) {{\n char *b;\n char t[4];\n if (r(&b, t) != 0) return -1;\n \
             x_free(b);\n return 0;\n }}"
        )
    }

    /// The callee's row when the slot is poisoned: the uncontracted reading.
    fn poisoned(object: &str) -> Outcome {
        (
            "Unknown".to_owned(),
            vec![
                format!("unknown_alias:{object}"),
                "unsupported:store through `*buf` without an out-parameter contract".to_owned(),
            ],
            Vec::new(),
        )
    }

    fn indirect() -> Outcome {
        (
            "Unknown".to_owned(),
            vec![
                "unknown_alias:o".to_owned(),
                "unsupported:indirect memory access is outside the resource projection".to_owned(),
                "unsupported:store through `*buf` without an out-parameter contract".to_owned(),
            ],
            Vec::new(),
        )
    }

    fn caller() -> Outcome {
        caller_refused("b")
    }

    // -- The positive shapes (rule 11r(9); each refused at base) ---------------

    #[test]
    fn a_fresh_object_released_after_the_slot() {
        expect(
            "`o = x_obj_new(); *buf = data; x_obj_destroy(o);`",
            &fresh("struct x_obj *o = x_obj_new();", "x_obj_destroy(o);"),
            &[("r", framed()), ("w", framed())],
        );
    }

    #[test]
    fn a_fresh_object_with_scalar_members_released_after_the_slot() {
        expect(
            "scalar and null member stores, a scalar member read",
            &fresh(
                "struct x_obj *o = x_obj_new();\n if (o) {\n o->n = 3;\n o->p = 0;\n }",
                "int k = o ? o->n : 0;\n (void)k;\n x_obj_destroy(o);",
            ),
            &[("r", framed()), ("w", framed())],
        );
    }

    #[test]
    fn a_possibly_null_fresh_object_released_under_its_test() {
        expect(
            "`if (o) x_obj_destroy(o);`",
            &fresh(
                "struct x_obj *o = x_obj_new();",
                "if (o)\n x_obj_destroy(o);",
            ),
            &[("r", framed()), ("w", framed())],
        );
    }

    #[test]
    fn a_fresh_object_assigned_after_a_null_initialiser() {
        expect(
            "`o = 0; o = x_obj_new();`",
            &fresh(
                "struct x_obj *o = 0;\n o = x_obj_new();",
                "x_obj_destroy(o);",
            ),
            &[("r", framed()), ("w", framed())],
        );
    }

    #[test]
    fn a_fresh_object_used_by_a_clean_call_before_the_slot() {
        expect(
            "`x_obj_use(o)` before the slot store, the release after",
            &fresh(
                "struct x_obj *o = x_obj_new();\n x_obj_use(o);",
                "x_obj_destroy(o);",
            ),
            &[("r", framed()), ("w", framed())],
        );
    }

    // -- Controls and near misses ---------------------------------------------

    #[test]
    fn a_release_before_the_slot_store_is_unchanged() {
        expect(
            "`x_obj_destroy(o)` before `*buf = data`",
            &fresh("struct x_obj *o = x_obj_new();\n x_obj_destroy(o);", ""),
            &[("r", safe()), ("w", safe())],
        );
    }

    #[test]
    fn a_borrowed_or_global_object_still_poisons() {
        expect(
            "an object from a non-owning result",
            &fresh("struct x_obj *o = x_obj_peek(1);", "x_obj_destroy(o);"),
            &[("r", poisoned("o")), ("w", released_in_callee())],
        );
        expect(
            "a file-scope object",
            &format!(
                "static struct x_obj *g_obj; {}",
                fresh("", "x_obj_destroy(g_obj);")
            ),
            &[("r", poisoned("g_obj")), ("w", released_in_callee())],
        );
    }

    #[test]
    fn a_formal_object_still_poisons() {
        expect(
            "the object is a formal",
            "static int r(char **buf, struct x_obj *o) {\n char *data = x_alloc(8);\n \
             if (!data) {\n return -1;\n }\n *buf = data;\n x_obj_destroy(o);\n return 0;\n } \
             int w(void) {\n char *b;\n if (r(&b, x_obj_new()) != 0) return -1;\n x_free(b);\n \
             return 0;\n }",
            &[
                ("r", poisoned("o")),
                (
                    "w",
                    (
                        "Unknown".to_owned(),
                        vec![
                            "unknown_alias:b".to_owned(),
                            "unknown_alias:b/r()".to_owned(),
                            "unsupported:unmodeled call, aggregate or indirect access in branch \
                             condition"
                                .to_owned(),
                        ],
                        Vec::new(),
                    ),
                ),
            ],
        );
    }

    #[test]
    fn a_member_stored_from_caller_memory_still_poisons() {
        for (label, prelude, extra) in [
            ("from the formal", "if (o)\n o->p = name;", ""),
            ("from the slot", "if (o)\n o->p = (char *)buf;", ""),
            (
                "from a global",
                "if (o)\n o->p = g_text;",
                "static char g_text[4]; ",
            ),
        ] {
            expect(
                label,
                &format!(
                    "{extra}{}",
                    fresh(
                        &format!("struct x_obj *o = x_obj_new();\n {prelude}"),
                        "x_obj_destroy(o);"
                    )
                ),
                &[("r", indirect()), ("w", caller())],
            );
        }
    }

    #[test]
    fn a_call_handing_the_object_caller_memory_still_poisons() {
        expect(
            "`x_obj_attach(o, name)` before the slot store",
            &fresh(
                "struct x_obj *o = x_obj_new();\n x_obj_attach(o, name);",
                "x_obj_destroy(o);",
            ),
            &[("r", poisoned("o")), ("w", caller())],
        );
        expect(
            "a second reaching actual of the release",
            &fresh(
                "struct x_obj *o = x_obj_new();",
                "x_obj_destroy_with(o, name);",
            ),
            &[("r", poisoned("o")), ("w", caller())],
        );
    }

    #[test]
    fn a_const_source_copied_into_the_object_still_poisons() {
        // A pointer to `const` is no write frame for 11r(8), but the callee
        // may read a caller pointer through it and store it into the object.
        expect(
            "`x_obj_fill(o, name)` before the slot store",
            &fresh(
                "struct x_obj *o = x_obj_new();\n x_obj_fill(o, name);",
                "x_obj_destroy(o);",
            ),
            &[("r", poisoned("o")), ("w", caller())],
        );
    }

    #[test]
    fn a_call_that_does_not_release_the_object_still_poisons() {
        expect(
            "`x_obj_use(o)` after the slot store",
            &fresh(
                "struct x_obj *o = x_obj_new();",
                "x_obj_use(o);\n x_obj_destroy(o);",
            ),
            &[("r", poisoned("o")), ("w", caller())],
        );
    }

    #[test]
    fn an_uncontracted_callee_still_refuses() {
        expect(
            "`x_obj_kill(o)`",
            &fresh("struct x_obj *o = x_obj_new();", "x_obj_kill(o);"),
            &[
                (
                    "r",
                    (
                        "Unknown".to_owned(),
                        vec![
                            "unsupported:call to uncontracted function `x_obj_kill`".to_owned(),
                            "unsupported:store through `*buf` without an out-parameter contract"
                                .to_owned(),
                        ],
                        Vec::new(),
                    ),
                ),
                ("w", caller()),
            ],
        );
    }

    #[test]
    fn a_constructor_handed_caller_memory_still_poisons() {
        // The rows' shape: `rd_kafka_op_req2(rkcg->rkcg_ops, …)`.
        expect(
            "`o = x_obj_new_in(name)`",
            &fresh("struct x_obj *o = x_obj_new_in(name);", "x_obj_destroy(o);"),
            &[("r", poisoned("o")), ("w", caller())],
        );
    }

    /// [`caller`] of a body that releases a record that is not shown to be its own:
    /// a borrowed result, a file-scope object, or one whose name is copied or
    /// has its address taken. A character pointer may denote it.
    fn released_in_callee() -> (String, Vec<String>, Vec<String>) {
        let (status, mut diagnostics, premises) = caller();
        diagnostics.insert(1, "unknown_alias:b/r()".to_owned());
        (status, diagnostics, premises)
    }

    #[test]
    fn a_copied_or_address_taken_object_still_poisons() {
        expect(
            "the release through a copy",
            &fresh(
                "struct x_obj *o = x_obj_new();\n struct x_obj *q = o;",
                "x_obj_destroy(q);",
            ),
            &[("r", poisoned("q")), ("w", released_in_callee())],
        );
        expect(
            "the object's address taken",
            &fresh(
                "struct x_obj *o = x_obj_new();\n struct x_obj **pp = &o;\n (void)pp;",
                "x_obj_destroy(o);",
            ),
            &[
                (
                    "r",
                    (
                        "Unknown".to_owned(),
                        vec![
                            "unknown_alias:o".to_owned(),
                            "unsupported:store through `*buf` without an out-parameter contract"
                                .to_owned(),
                            "unsupported:unsupported assignment expression".to_owned(),
                        ],
                        Vec::new(),
                    ),
                ),
                ("w", released_in_callee()),
            ],
        );
    }

    #[test]
    fn the_move_out_shape_still_refuses() {
        // A pointer member read is never part of the clean reading.
        expect(
            "`*buf = o->p; o->p = 0; x_obj_destroy(o);`",
            "static int r(char **buf, char *name) {\n struct x_obj *o = x_obj_new();\n \
             if (!o)\n return -1;\n *buf = o->p;\n o->p = 0;\n x_obj_destroy(o);\n return 0;\n } \
             int w(void) {\n char *b;\n char t[4];\n if (r(&b, t) != 0) return -1;\n x_free(b);\n \
             return 0;\n }",
            &[
                (
                    "r",
                    (
                        "Unknown".to_owned(),
                        vec![
                            "unsupported:indirect memory access is outside the resource projection"
                                .to_owned(),
                        ],
                        Vec::new(),
                    ),
                ),
                ("w", caller()),
            ],
        );
    }
}

mod confined_writes {
    use super::*;

    fn analyze_with(extra_contracts: &str, body: &str) -> LegacyProgramSummary {
        let mut combined = String::from(CONTRACTS);
        combined.push('\n');
        combined.push_str(extra_contracts);
        let contracts =
            load_resource_contract_sources(&BTreeMap::from([("confined.qv".to_owned(), combined)]))
                .expect("synthetic contracts load");
        let source = format!("{DECLARATIONS}\n{body}\n");
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "r",
            &contracts,
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
        program(&result).clone()
    }

    #[test]
    fn confined_handle_and_fresh_slot_memcpy_certify_while_unconfined_poisons() {
        let extra = "\
extern fn x_confined(h: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(h);\n\
           ensures normal resource_confined_writes(h); ensures normal resource_return_none(); };\n\
extern fn x_unconfined(h: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(h);\n\
           ensures normal resource_return_none(); };";

        let confined_summary = analyze_with(
            extra,
            "void x_confined(void *h);\n\
             int r(void *h, const char *src, __SIZE_TYPE__ len, char **output, __SIZE_TYPE__ *output_len) {\n\
                 int ret = -1;\n\
                 *output = (void *)0;\n\
                 *output_len = 0;\n\
                 *output = x_alloc(len + 1);\n\
                 if (*output == (void *)0) {\n\
                     goto cleanup;\n\
                 }\n\
                 x_memcpy(*output, src, len);\n\
                 (*output)[len] = '\\0';\n\
                 *output_len = len;\n\
                 ret = 0;\n\
             cleanup:\n\
                 x_confined(h);\n\
                 return ret;\n\
             }",
        );
        let r = &confined_summary.functions["r"];
        assert_eq!(
            format!("{:?}", r.status),
            "Safe",
            "expected Safe, got diags: {:?}",
            r.diagnostics
        );

        let unconfined_summary = analyze_with(
            extra,
            "void x_unconfined(void *h);\n\
             int r(void *h, const char *src, __SIZE_TYPE__ len, char **output, __SIZE_TYPE__ *output_len) {\n\
                 int ret = -1;\n\
                 *output = (void *)0;\n\
                 *output_len = 0;\n\
                 *output = x_alloc(len + 1);\n\
                 if (*output == (void *)0) {\n\
                     goto cleanup;\n\
                 }\n\
                 x_memcpy(*output, src, len);\n\
                 (*output)[len] = '\\0';\n\
                 *output_len = len;\n\
                 ret = 0;\n\
             cleanup:\n\
                 x_unconfined(h);\n\
                 return ret;\n\
             }",
        );
        let r_bad = &unconfined_summary.functions["r"];
        assert_eq!(format!("{:?}", r_bad.status), "Unknown");
    }

    #[test]
    fn wasm_v2_cleanup_loop_shape_certifies() {
        let extra = "\
extern fn x_confined(h: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(h);\n\
           ensures normal resource_confined_writes(h); ensures normal resource_return_none(); };\n\
extern fn x_confined_u32(h: ptr<mut, u8>, v: u32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(h);\n\
           ensures normal resource_confined_writes(h); ensures normal resource_borrowed(v);\n\
           ensures normal resource_return_none(); };";

        let summary = analyze_with(
            extra,
            "struct x_ts { unsigned int sec; };\n\
             struct x_time { struct x_ts tm; };\n\
             struct x_val { int kind; union { unsigned int i32; void *ref; } of; };\n\
             void x_confined(void *h);\n\
             void x_confined_u32(void *h, unsigned int v);\n\
             int r(void *h, struct x_time t, const char *src, __SIZE_TYPE__ len, char **output, __SIZE_TYPE__ *output_len) {\n\
                 struct x_val args[6] = {0};\n\
                 unsigned int buffers[2] = {0};\n\
                 int index;\n\
                 int ret = -1;\n\
                 *output = (void *)0;\n\
                 *output_len = 0;\n\
                 if (len == 0) {\n\
                     return -1;\n\
                 }\n\
                 buffers[0] = 1;\n\
                 buffers[1] = 2;\n\
                 args[2].of.i32 = t.tm.sec;\n\
                 if (!buffers[0] || !buffers[1]) {\n\
                     goto cleanup;\n\
                 }\n\
                 *output = x_alloc(len + 1);\n\
                 if (*output == (void *)0) {\n\
                     goto cleanup;\n\
                 }\n\
                 x_memcpy(*output, src, len);\n\
                 (*output)[len] = '\\0';\n\
                 *output_len = len;\n\
                 ret = 0;\n\
             cleanup:\n\
                 x_confined(h);\n\
                 for (index = 0; index < 2; index++) {\n\
                     if (buffers[index] != 0) {\n\
                         x_confined_u32(h, buffers[index]);\n\
                     }\n\
                 }\n\
                 return ret;\n\
             }",
        );
        let r = &summary.functions["r"];
        assert_eq!(
            format!("{:?}", r.status),
            "Safe",
            "expected Safe, got diags: {:?}",
            r.diagnostics
        );
    }
}

// -- Card OUT-SLOT-CONST-POINTEE-DEEP-REACH ----------------------------------
//
// Rule 11r(8) tightening: a `const`-pointee actual is excluded only when its
// pointee type is provably pointer-free (scalar, enumeration, or a complete
// record/union whose fields are transitively pointer-free). `const void *`
// (unless implicitly bitcast from a provably pointer-free pointer), opaque or
// incomplete records, records/unions holding pointer members, and `const`
// pointers to pointers (`char *const *`) all poison a bound out slot.

mod const_pointee_deep_reach {
    use super::*;

    const DEEP_CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_read_ptr(p: ptr<const, u8>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

    fn run_case(label: &str, decls: &str, body: &str, expected: &[(&str, Outcome)]) {
        if !clang_available() {
            return;
        }
        let contracts = load_resource_contract_sources(&BTreeMap::from([(
            "const_pointee_deep_reach.qv".to_owned(),
            DEEP_CONTRACTS.to_owned(),
        )]))
        .expect("the synthetic deep-reach contracts load");
        let source =
            format!("char *x_alloc(__SIZE_TYPE__ n); void x_free(void *p);\n{decls}\n{body}");
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "w",
            &contracts,
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
        if let UnrestrictedLegacyResult::Safe(certificate) = &result {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
        }
        let measured = program(&result)
            .functions
            .iter()
            .map(|(name, function)| {
                let mut keys = function
                    .diagnostics
                    .iter()
                    .map(|diagnostic| key(&diagnostic.kind))
                    .collect::<Vec<_>>();
                keys.sort();
                keys.dedup();
                let premises = function
                    .rule_obligations
                    .premises
                    .iter()
                    .map(|carriage| format!("{}:{}", carriage.rule, carriage.name))
                    .collect::<Vec<_>>();
                (
                    name.clone(),
                    (format!("{:?}", function.status), keys, premises),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let expected = expected
            .iter()
            .map(|(name, outcome)| ((*name).to_owned(), outcome.clone()))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(measured, expected, "{label}\n{source}");
    }

    // -- Negative controls: MUST poison the bound out slot -------------------

    #[test]
    fn const_struct_with_pointer_member_poisons() {
        // FQ-30 counterexample: `const struct x_holder *p` lets the callee
        // load `p->slot` (non-const `char **`) and overwrite `*buf`.
        run_case(
            "`const struct x_holder *` holding a mutable pointer member",
            "struct x_holder { char **slot; };\nint x_read_ptr(const struct x_holder *p);",
            "static int r(char **buf, const struct x_holder *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const struct x_holder *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", refused("buf")), ("w", caller_refused("b"))],
        );
    }

    #[test]
    fn const_nested_struct_with_pointer_member_poisons() {
        run_case(
            "`const struct x_outer *` transitively holding a pointer member",
            "struct x_inner { char **slot; };\n\
             struct x_outer { int tag; struct x_inner inner; };\n\
             int x_read_ptr(const struct x_outer *p);",
            "static int r(char **buf, const struct x_outer *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const struct x_outer *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", refused("buf")), ("w", caller_refused("b"))],
        );
    }

    #[test]
    fn const_union_with_pointer_member_poisons() {
        run_case(
            "`const union x_u_ptr *` holding a pointer member",
            "union x_u_ptr { int k; char **slot; };\n\
             int x_read_ptr(const union x_u_ptr *p);",
            "static int r(char **buf, const union x_u_ptr *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const union x_u_ptr *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", refused("buf")), ("w", caller_refused("b"))],
        );
    }

    #[test]
    fn const_opaque_incomplete_record_poisons() {
        run_case(
            "`const struct x_opaque *` (incomplete record) fails closed",
            "struct x_opaque;\nint x_read_ptr(const struct x_opaque *p);",
            "static int r(char **buf, const struct x_opaque *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const struct x_opaque *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", refused("buf")), ("w", caller_refused("b"))],
        );
    }

    #[test]
    fn const_void_pointer_actual_poisons() {
        run_case(
            "`const void *` passed directly fails closed",
            "int x_read_ptr(const void *p);",
            "static int r(char **buf, const void *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const void *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", refused("buf")), ("w", caller_refused("b"))],
        );
    }

    #[test]
    fn const_void_parameter_with_pointer_bearing_actual_poisons() {
        run_case(
            "`const struct x_holder *` implicitly converted to `const void *` fails closed",
            "struct x_holder { char **slot; };\nint x_read_ptr(const void *p);",
            "static int r(char **buf, const struct x_holder *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const struct x_holder *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", refused("buf")), ("w", caller_refused("b"))],
        );
    }

    #[test]
    fn const_pointer_to_mutable_pointer_poisons() {
        run_case(
            "`char *const *` (pointer to const pointer to mutable char) fails closed",
            "static int read_pp(char *const *p) { return p != 0; }",
            "static int r(char **buf, char *const *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             read_pp(p);\n\
             return 0;\n\
             }\n\
             int w(char *const *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[
                ("r", refused("buf")),
                ("read_pp", safe()),
                ("w", caller_refused("b")),
            ],
        );
    }

    // -- Positive controls: provably pointer-free `const` pointees keep ------

    #[test]
    fn const_scalar_pointees_keep() {
        run_case(
            "`const char *` keeps the bound out slot",
            "int x_read_ptr(const char *p);",
            "static int r(char **buf, const char *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const char *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", framed()), ("w", framed())],
        );
        run_case(
            "`const int *` keeps the bound out slot",
            "int x_read_ptr(const int *p);",
            "static int r(char **buf, const int *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const int *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", framed()), ("w", framed())],
        );
    }

    #[test]
    fn const_pointer_free_struct_and_typedef_keep() {
        run_case(
            "`const struct x_pod *` (transitively scalar-only fields) keeps the bound out slot",
            "struct x_inner_pod { int a; char tag[4]; };\n\
             struct x_pod { int n; struct x_inner_pod inner; };\n\
             int x_read_ptr(const struct x_pod *p);",
            "static int r(char **buf, const struct x_pod *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const struct x_pod *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", framed()), ("w", framed())],
        );
        run_case(
            "`const x_pod_alias_t *` (typedef to anonymous scalar-only struct) keeps the bound out slot",
            "typedef struct { int a; char b[4]; } x_pod_alias_t;\n\
             int x_read_ptr(const x_pod_alias_t *p);",
            "static int r(char **buf, const x_pod_alias_t *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const x_pod_alias_t *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", framed()), ("w", framed())],
        );
    }

    #[test]
    fn const_pointer_free_union_keeps() {
        run_case(
            "`const union x_u_pod *` (scalar-only fields) keeps the bound out slot",
            "union x_u_pod { int a; char b[4]; };\n\
             int x_read_ptr(const union x_u_pod *p);",
            "static int r(char **buf, const union x_u_pod *p) {\n\
             char *data = x_alloc(8);\n\
             if (!data) return -1;\n\
             *buf = data;\n\
             x_read_ptr(p);\n\
             return 0;\n\
             }\n\
             int w(const union x_u_pod *p) {\n\
             char *b;\n\
             if (r(&b, p) != 0) return -1;\n\
             x_free(b);\n\
             return 0;\n\
             }",
            &[("r", framed()), ("w", framed())],
        );
    }
}
