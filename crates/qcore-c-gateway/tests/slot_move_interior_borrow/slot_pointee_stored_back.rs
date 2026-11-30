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

//! Card SLOT-POINTEE-RESULT-STORED-BACK (rule 12x amended): Fluent Bit's
//! idiom `tmp = flb_sds_printf(&s, ...); if (!tmp) { ... } s = tmp;` and its
//! near misses, over the production modules (`quirin-provider-cfl`
//! `cfl/sds_lifetime.qv`, `quirin-provider-fluent-bit`
//! `fluent_bit/sds_lifetime.qv`). Every refusal is `Unknown`, never a
//! violation, unless a shape pins an accusation the base already made; a
//! `Safe` here is over trusted declarations and promotes nothing. A module of
//! `slot_move_interior_borrow.rs`, so the suite gains no test target
//! (GATE-SCOPE-READ-CENSUS-FLOOR).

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
/// `slot_move_forms.rs` does), a borrowing reader, and `sds_view`, a rule 12y
/// borrowed result of its parent that is not the parent's own value.
const EXTRA: &str = "\
module contract;\n\
extern fn flb_sds_destroy(ptr: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(ptr, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn use_str(s: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };\n\
extern fn sds_view(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_borrowed_from(p, nonnull); };";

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
void use_str(const char *s);
char *sds_view(char *p);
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
    Accused(&'static str),
}

/// The leaf of a use after the slot changed (rule 12y's ending, rule 12x).
const ENDED: &str = "interior-borrow-ended";
/// The leaf of a use of an alias of the moved object.
const ALIAS: &str = "slot-move-alias";
/// The leaf of a borrow handed back or released (rule 12y: a derived binding
/// owns nothing).
const HANDED: &str = "UnknownAlias";
/// A leak the base already accuses: the slot's object really is lost (a NULL
/// stored over it, or another object stored over a live slot). Pinned, not
/// this card's.
const LEAK: &str = "Leak";

/// `(name, caller source, expectation)`, one per shape.
const SHAPES: &[(&str, &str, Expect)] = &[
    // ---- the idiom ----
    (
        // `flb_task_running_print` (`src/flb_task.c:526-535`), unrolled.
        "flb printf, tested, stored back",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"%s \", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } s = tmp; flb_sds_destroy(s); return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        "flb printf, compared with NULL, stored back",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"%s \", v); \
         if (tmp == 0) { flb_sds_destroy(s); return -1; } s = tmp; flb_sds_destroy(s); return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        // `flb_task_running_print`'s loop.
        "flb printf in a loop, tested, stored back",
        "int caller(int n) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; int i; \
         if (!s) return -1; for (i = 0; i < n; i++) { tmp = flb_sds_printf(&s, \"%d \", i); \
         if (!tmp) { flb_sds_destroy(s); return -1; } s = tmp; } \
         flb_sds_destroy(s); return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        "flb printf, stored back twice",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"%s\", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } s = tmp; \
         tmp = flb_sds_printf(&s, \"x\"); if (!tmp) { flb_sds_destroy(s); return -1; } s = tmp; \
         use_str(s); flb_sds_destroy(s); return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        "flb printf, a copy of the result stored back",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         flb_sds_t q; if (!s) return -1; tmp = flb_sds_printf(&s, \"%s\", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } q = tmp; s = q; flb_sds_destroy(s); \
         return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        "cfl printf, tested, stored back",
        "int caller(int n) { cfl_sds_t s = cfl_sds_create(\"a\"); cfl_sds_t tmp; \
         if (!s) return -1; tmp = cfl_sds_printf(&s, \"%d\", n); \
         if (!tmp) { cfl_sds_destroy(s); return -1; } s = tmp; cfl_sds_destroy(s); return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        "flb cat_utf8, tested, stored back",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create(\"a\"); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_cat_utf8(&s, v, 3); \
         if (!tmp) { flb_sds_destroy(s); return -1; } s = tmp; flb_sds_destroy(s); return 0; }",
        Expect::Refused(HANDED),
    ),
    // ---- near misses: each keeps r108's reading ----
    (
        // `tmp` may be NULL: on failure `s = tmp` loses the string.
        "flb printf, stored back untested",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"%s \", v); s = tmp; \
         flb_sds_destroy(s); return 0; }",
        Expect::Refused(HANDED),
    ),
    (
        "flb printf, stored back on the NULL arm",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"%s \", v); \
         if (!tmp) { s = tmp; return -1; } flb_sds_destroy(s); return 0; }",
        Expect::Accused(LEAK),
    ),
    (
        "flb printf, stored back after the slot moved again",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"%s \", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } flb_sds_printf(&s, \"y\"); s = tmp; \
         flb_sds_destroy(s); return 0; }",
        Expect::Refused(ENDED),
    ),
    (
        "flb printf, stored into another slot",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); \
         flb_sds_t t = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; if (!t) { flb_sds_destroy(s); return -1; } \
         tmp = flb_sds_printf(&t, \"%s\", v); \
         if (!tmp) { flb_sds_destroy(s); flb_sds_destroy(t); return -1; } \
         s = tmp; flb_sds_destroy(s); return 0; }",
        Expect::Accused(LEAK),
    ),
    (
        "flb printf, stored back, the result read after",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"%s \", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } s = tmp; use_str(tmp); \
         flb_sds_destroy(s); return 0; }",
        Expect::Refused(ENDED),
    ),
    (
        "flb printf, stored back, an old alias read after",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         flb_sds_t old; if (!s) return -1; old = s; tmp = flb_sds_printf(&s, \"%s \", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } s = tmp; use_str(old); \
         flb_sds_destroy(s); return 0; }",
        Expect::Refused(ALIAS),
    ),
    (
        "flb printf, another string stored into the slot",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         flb_sds_t other; if (!s) return -1; tmp = flb_sds_printf(&s, \"%s \", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } other = flb_sds_create(\"b\"); \
         if (!other) { flb_sds_destroy(s); return -1; } flb_sds_destroy(s); s = other; \
         flb_sds_destroy(s); return 0; }",
        Expect::Safe,
    ),
    (
        "flb printf, another string stored over the live slot",
        "int caller(const char *v) { flb_sds_t s = flb_sds_create_size(64); flb_sds_t tmp; \
         flb_sds_t other; if (!s) return -1; tmp = flb_sds_printf(&s, \"%s \", v); \
         if (!tmp) { flb_sds_destroy(s); return -1; } other = flb_sds_create(\"b\"); \
         if (!other) { flb_sds_destroy(s); return -1; } s = other; \
         flb_sds_destroy(s); return 0; }",
        Expect::Accused(LEAK),
    ),
    (
        // A rule 12y borrow of the slot that is not its value: no no-op.
        "an interior borrow of the slot stored back",
        "int caller(void) { flb_sds_t s = flb_sds_create(\"a\"); flb_sds_t c; \
         if (!s) return -1; c = sds_view(s); s = c; flb_sds_destroy(s); return 0; }",
        Expect::Refused(HANDED),
    ),
];

#[test]
fn every_stored_back_shape_reads_as_pinned() {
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
            Expect::Accused(key) => {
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
