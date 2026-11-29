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

//! Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS (PROBE: the base readings): the four slot movers whose result or
//! variadic tail v1 could not state (`cfl_sds_printf`, `flb_sds_printf`,
//! `flb_sds_cat_utf8`, `flb_sds_snprintf`), over the production modules
//! (`quirin-provider-cfl` `cfl/sds_lifetime.qv`, `quirin-provider-fluent-bit`
//! `fluent_bit/sds_lifetime.qv`), in every call shape the card names: the
//! result discarded, bound and read before the slot changes, read after the
//! slot is freed or moved, handed back, stored through a place, and each
//! with and without a trailing argument. Every refusal is `Unknown`, never a
//! violation; a `Safe` here is over trusted declarations and promotes
//! nothing. A module of `slot_move_interior_borrow.rs` (rule 12x's own
//! target), so the suite gains no test target (GATE-SCOPE-READ-CENSUS-FLOOR).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::clang_available;

const CFL: &str =
    include_str!("../../../../providers/quirin-provider-cfl/contracts/cfl/sds_lifetime.qv");
const FLB: &str = include_str!(
    "../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv"
);

/// `flb_sds_destroy` as `fluent_bit/resource_memory.qv` states it (copied, as
/// `flb_sds_contracts.rs` does), and a borrowing reader and a consuming sink
/// for the result tests.
const EXTRA: &str = "\
module contract;\n\
extern fn flb_sds_destroy(ptr: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(ptr, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn use_str(s: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn take_str(s: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(s, nullable);\n\
           ensures normal resource_return_none(); };";

/// The prototypes at Fluent Bit 046accf6 (`cfl_sds.h`, `flb_sds.h`).
/// `__SIZE_TYPE__` keeps the `usize` positions readable under LLP64 as under
/// LP64 (docs/development/windows-types.md).
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef char *cfl_sds_t;
typedef char *flb_sds_t;
cfl_sds_t cfl_sds_create(const char *str);
void cfl_sds_destroy(cfl_sds_t s);
cfl_sds_t cfl_sds_printf(cfl_sds_t *sds, const char *fmt, ...);
flb_sds_t flb_sds_create(const char *str);
flb_sds_t flb_sds_create_size(size_t size);
void flb_sds_destroy(flb_sds_t s);
flb_sds_t flb_sds_printf(flb_sds_t *sds, const char *fmt, ...);
flb_sds_t flb_sds_cat_utf8(flb_sds_t *sds, const char *str, int str_len);
int flb_sds_snprintf(flb_sds_t *str, size_t size, const char *fmt, ...);
void use_str(const char *s);
void take_str(char *s);
struct holder { char *text; };
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("cfl/sds_lifetime.qv".to_owned(), CFL.to_owned()),
        ("fluent_bit/sds_lifetime.qv".to_owned(), FLB.to_owned()),
        ("fluent_bit/extra.qv".to_owned(), EXTRA.to_owned()),
    ]))
    .expect("the production modules load")
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

/// The status and leaves of `caller` in the unit `PRELUDE + source`.
fn caller(source: &str) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "caller",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let row = &summary_of(&outcome)
        .unwrap_or_else(|| panic!("no summary: {outcome:?}"))
        .functions["caller"];
    (
        row.status,
        row.diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    )
}

/// What a shape must read: `Safe`, or `Unknown` with a leaf naming the key.
#[derive(Clone, Copy, Debug)]
enum Expect {
    Safe,
    Refused(&'static str),
    /// `Unsafe` with a leaf naming the key: a provisional finding over the
    /// declarations, never an upstream claim.
    Unsafe(&'static str),
}

/// The leaf of a use after the slot changed (rule 12y's ending, rule 12x).
#[allow(dead_code)] // the semantic commit reads it
const ENDED: &str = "interior-borrow-ended";
/// The leaf of an actual naming the slot's object or a borrow of it.
#[allow(dead_code)] // the semantic commit reads it
const ALIAS: &str = "slot-move-alias";
/// The leaf of a result used where no borrow can be bound.
#[allow(dead_code)] // the semantic commit reads it
const RESULT: &str = "slot-pointee-result-undecided";
/// The leaf of a borrow handed back or released (rule 12y: a derived binding
/// owns nothing).
const HANDED: &str = "UnknownAlias";
/// The leaf of a slot the call cannot decide.
const UNDECIDED: &str = "slot-move-undecided";

/// `(name, caller source, expectation)`, one per shape.
const SHAPES: &[(&str, &str, Expect)] = &[
    // ---- cfl_sds_printf (`nullable` slot) ----
    (
        "cfl discarded, no tail",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return -1; \
         cfl_sds_printf(&s, \"x\"); cfl_sds_destroy(s); return 0; }",
        Expect::Safe,
    ),
    (
        "cfl discarded, tail",
        "int caller(int n) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return -1; \
         cfl_sds_printf(&s, \"%d\", n); cfl_sds_destroy(s); return 0; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
    (
        "cfl caller slot, tail",
        "int caller(cfl_sds_t *buf, const char *name) { \
         cfl_sds_printf(buf, \"%s\", name); cfl_sds_printf(buf, \"x\"); return 0; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
    (
        "cfl bound, read before the slot changes, no tail",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; if (!s) return -1; \
         r = cfl_sds_printf(&s, \"x\"); if (!r) { cfl_sds_destroy(s); return -1; } \
         use_str(r); cfl_sds_destroy(s); return 0; }",
        Expect::Safe,
    ),
    (
        "cfl bound, read before the slot changes, tail",
        "int caller(int n) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; if (!s) return -1; \
         r = cfl_sds_printf(&s, \"%d\", n); if (r == 0) { cfl_sds_destroy(s); return -1; } \
         use_str(r); cfl_sds_destroy(s); return 0; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
    (
        "cfl bound, read after the slot is freed",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; if (!s) return -1; \
         r = cfl_sds_printf(&s, \"x\"); cfl_sds_destroy(s); use_str(r); return 0; }",
        Expect::Safe,
    ),
    (
        "cfl bound, read after the slot moved again",
        "int caller(int n) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; if (!s) return -1; \
         r = cfl_sds_printf(&s, \"x\"); cfl_sds_printf(&s, \"%d\", n); use_str(r); \
         cfl_sds_destroy(s); return 0; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
    (
        "cfl bound, read after the slot is overwritten",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; cfl_sds_t t; \
         if (!s) return -1; r = cfl_sds_printf(&s, \"x\"); t = s; s = 0; use_str(r); \
         cfl_sds_destroy(t); return 0; }",
        Expect::Safe,
    ),
    (
        "cfl bound, handed back",
        "cfl_sds_t caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; \
         if (!s) return 0; r = cfl_sds_printf(&s, \"x\"); \
         if (!r) { cfl_sds_destroy(s); return 0; } return r; }",
        Expect::Unsafe("Leak"),
    ),
    (
        "cfl returned directly",
        "cfl_sds_t caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return 0; \
         return cfl_sds_printf(&s, \"x\"); }",
        Expect::Unsafe("Leak"),
    ),
    (
        "cfl bound, released through the result",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; if (!s) return -1; \
         r = cfl_sds_printf(&s, \"x\"); if (!r) { cfl_sds_destroy(s); return -1; } \
         cfl_sds_destroy(r); return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        "cfl stored through a place",
        "int caller(struct holder *h) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return -1; \
         h->text = cfl_sds_printf(&s, \"x\"); cfl_sds_destroy(s); return 0; }",
        Expect::Safe,
    ),
    (
        "cfl bound, copied, read after the slot is freed",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; cfl_sds_t q; \
         if (!s) return -1; r = cfl_sds_printf(&s, \"x\"); q = r; cfl_sds_destroy(s); \
         use_str(q); return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        "cfl tested in place",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return -1; \
         if (!cfl_sds_printf(&s, \"x\")) { cfl_sds_destroy(s); return -1; } \
         cfl_sds_destroy(s); return 0; }",
        Expect::Safe,
    ),
    (
        // Rule 11w's tail widening is a statement fallback: a tail inside a
        // condition is the condition reader's refusal, not this card's.
        "cfl tested in place, tail",
        "int caller(const char *v) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return -1; \
         if (!cfl_sds_printf(&s, \"%s\", v)) { cfl_sds_destroy(s); return -1; } \
         cfl_sds_destroy(s); return 0; }",
        Expect::Refused("branch condition"),
    ),
    (
        "cfl compared in place",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return -1; \
         if (cfl_sds_printf(&s, \"x\") == 0) { cfl_sds_destroy(s); return -1; } \
         cfl_sds_destroy(s); return 0; }",
        Expect::Safe,
    ),
    (
        "cfl bound to the slot itself",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return -1; \
         s = cfl_sds_printf(&s, \"x\"); cfl_sds_destroy(s); return 0; }",
        Expect::Refused(UNDECIDED),
    ),
    (
        "cfl bound over a caller's slot",
        "int caller(cfl_sds_t *buf) { cfl_sds_t r; r = cfl_sds_printf(buf, \"x\"); \
         use_str(r); return 0; }",
        Expect::Safe,
    ),
    (
        "cfl the slot's object in the tail",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); if (!s) return -1; \
         cfl_sds_printf(&s, \"%s\", s); cfl_sds_destroy(s); return 0; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
    (
        "cfl an alias of the slot's object in the tail",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t old; if (!s) return -1; \
         old = s; cfl_sds_printf(&s, \"%s\", old); cfl_sds_destroy(s); return 0; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
    (
        "cfl the result in the next call's tail",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; if (!s) return -1; \
         r = cfl_sds_printf(&s, \"x\"); if (!r) { cfl_sds_destroy(s); return -1; } \
         cfl_sds_printf(&s, \"%s\", r); cfl_sds_destroy(s); return 0; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
    (
        "cfl the result as the next call's format",
        "int caller(void) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t r; if (!s) return -1; \
         r = cfl_sds_printf(&s, \"x\"); if (!r) { cfl_sds_destroy(s); return -1; } \
         cfl_sds_printf(&s, r); cfl_sds_destroy(s); return 0; }",
        Expect::Safe,
    ),
    // ---- flb_sds_printf (`nonnull` slot) ----
    (
        "flb printf discarded, no tail",
        "int caller(void) { flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
         flb_sds_printf(&s, \"x\"); flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb printf discarded, tail",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
         flb_sds_printf(&s, \"%s=%d\", v, 3); flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb printf bound, tested and read",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"%s\", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } use_str(tmp); flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb printf bound, tested, then the slot used",
        "int caller(void) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"x\"); \
         if (!tmp) { flb_sds_destroy(s); return -1; } use_str(s); flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb printf bound, read after the slot is freed",
        "int caller(void) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"x\"); \
         if (!tmp) { flb_sds_destroy(s); return -1; } flb_sds_destroy(s); use_str(tmp); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb printf bound, handed back",
        "flb_sds_t caller(void) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return 0; tmp = flb_sds_printf(&s, \"x\"); \
         if (!tmp) { flb_sds_destroy(s); return 0; } return tmp; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb printf possibly NULL slot",
        "int caller(void) { flb_sds_t s = flb_sds_create_size(64); \
         flb_sds_printf(&s, \"x\"); flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb printf the slot's object in the tail",
        "int caller(void) { flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
         flb_sds_printf(&s, \"%s\", s); flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    // ---- flb_sds_cat_utf8 (`nonnull` slot, no tail) ----
    (
        "flb cat_utf8 discarded",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
         flb_sds_cat_utf8(&s, v, 3); flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb cat_utf8 bound, tested",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create(\"a\"); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_cat_utf8(&s, v, 3); \
         if (!tmp) { flb_sds_destroy(s); return -1; } flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb cat_utf8 bound, read after the slot is freed",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create(\"a\"); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_cat_utf8(&s, v, 3); flb_sds_destroy(s); \
         use_str(tmp); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    (
        "flb cat_utf8 the slot's object as the source",
        "int caller(void) { flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
         flb_sds_cat_utf8(&s, s, 1); flb_sds_destroy(s); return 0; }",
        Expect::Refused("call to uncontracted function"),
    ),
    // ---- flb_sds_snprintf (`nonnull` slot, scalar result) ----
    (
        "flb snprintf no tail",
        "int caller(void) { flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
         flb_sds_snprintf(&s, 4, \"x\"); flb_sds_destroy(s); return 0; }",
        Expect::Safe,
    ),
    (
        "flb snprintf tail, result bound",
        "int caller(int n) { flb_sds_t s = flb_sds_create(\"a\"); int ret; if (!s) return -1; \
         ret = flb_sds_snprintf(&s, 4, \"%d\", n); flb_sds_destroy(s); return ret; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
    (
        "flb snprintf the slot's object in the tail",
        "int caller(void) { flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
         flb_sds_snprintf(&s, 4, \"%s\", s); flb_sds_destroy(s); return 0; }",
        Expect::Refused("arguments beyond the declared parameters"),
    ),
];

#[test]
fn every_shape_of_the_four_slot_movers_reads_as_pinned() {
    if !clang_available() {
        return;
    }
    let mut wrong = Vec::new();
    for (name, source, expect) in SHAPES {
        let (status, leaves) = caller(source);
        let holds = match expect {
            Expect::Safe => status == AnalysisStatus::Safe,
            Expect::Refused(key) => {
                status == AnalysisStatus::Unknown && leaves.iter().any(|leaf| leaf.contains(key))
            }
            Expect::Unsafe(key) => {
                status == AnalysisStatus::Unsafe && leaves.iter().any(|leaf| leaf.contains(key))
            }
        };
        if !holds {
            wrong.push(format!(
                "{name}: expected {expect:?}, read {status:?} {leaves:?}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
