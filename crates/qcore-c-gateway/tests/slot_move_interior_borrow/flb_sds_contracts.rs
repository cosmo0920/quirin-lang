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

//! Card FLB-SDS-REALLOC-CONTRACTS: the production `flb_sds` declarations
//! (`providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv`)
//! against the call shapes Fluent Bit 046accf6 uses them in: the
//! reallocators through the result (`flb_sds_cat`, `flb_sds_copy`,
//! `flb_sds_increase`), the slot movers (`flb_sds_cat_safe`,
//! `flb_sds_snprintf`, rule 12x) and the constructors. An old alias after a
//! reallocation is refused, the failure arm keeps the string or the slot, a
//! co-actual naming the old object is refused, and a string that may be NULL
//! at a `nonnull` position is refused. Every refusal is `Unknown`, never a
//! violation. A `Safe` here is over trusted declarations and promotes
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

const SDS: &str = include_str!(
    "../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv"
);

/// `flb_sds_destroy` and `flb_sds_create_len` as `fluent_bit/resource_memory.qv`
/// states them, spelled here because that module's `#include` of libc is not
/// resolved by this loader (the clauses are copied, not restated), and a
/// borrowing reader for the alias tests.
const DESTROY: &str = "\
module contract;\n\
extern fn flb_sds_destroy(ptr: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(ptr, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn flb_sds_create_len(str: ptr<const, u8>, len: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(str);\n\
           ensures normal resource_borrowed(len); ensures normal resource_return_owned(nullable); };\n\
extern fn use_str(s: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };";

/// `include/fluent-bit/flb_sds.h`'s prototypes at 046accf6. `__SIZE_TYPE__`
/// keeps the `usize` positions readable under LLP64 as under LP64
/// (docs/development/windows-types.md).
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef char *flb_sds_t;
flb_sds_t flb_sds_create(const char *str);
flb_sds_t flb_sds_create_len(const char *str, int len);
flb_sds_t flb_sds_create_size(size_t size);
int flb_sds_trim(flb_sds_t s);
flb_sds_t flb_sds_cat(flb_sds_t s, const char *str, int len);
int flb_sds_cat_safe(flb_sds_t *buf, const char *str, int len);
flb_sds_t flb_sds_increase(flb_sds_t s, size_t len);
flb_sds_t flb_sds_copy(flb_sds_t s, const char *str, int len);
void flb_sds_destroy(flb_sds_t s);
int flb_sds_snprintf(flb_sds_t *str, size_t size, const char *fmt, ...);
void use_str(const char *s);
flb_sds_t flb_sds_printf(flb_sds_t *sds, const char *fmt, ...);
flb_sds_t flb_sds_cat_utf8(flb_sds_t *sds, const char *str, int len);
flb_sds_t flb_sds_cat_esc(flb_sds_t s, const char *str, int len, char *esc, size_t esc_size);
";

fn contracts(extra: Option<&str>) -> ResourceContracts {
    let mut modules = BTreeMap::from([
        ("fluent_bit/sds_lifetime.qv".to_owned(), SDS.to_owned()),
        ("fluent_bit/destroy.qv".to_owned(), DESTROY.to_owned()),
    ]);
    if let Some(extra) = extra {
        modules.insert("fluent_bit/extra.qv".to_owned(), extra.to_owned());
    }
    load_resource_contract_sources(&modules).expect("the production module loads")
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    kinds: Vec<String>,
}

impl Row {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
    fn refused(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }
    fn mentions(&self, key: &str) -> bool {
        self.kinds.iter().any(|kind| kind.contains(key))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

/// The row of `caller` in the unit `PRELUDE + source`.
fn caller(source: &str) -> Row {
    caller_with(source, None)
}

/// The row of `caller` with one more contract module loaded.
fn caller_with(source: &str, extra: Option<&str>) -> Row {
    let text = format!("{PRELUDE}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "caller",
        &contracts(extra),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let row = &summary_of(&outcome)
        .unwrap_or_else(|| panic!("no summary: {outcome:?}"))
        .functions["caller"];
    Row {
        status: row.status,
        kinds: row
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

/// The refusal of a reallocating call handed its own object again (rule 109).
const CO_ACTUAL: &str = "reallocation-co-actual";
/// The slot-move refusals (rule 12x).
const UNDECIDED: &str = "slot-move-undecided";
const SLOT_ALIAS: &str = "slot-move-alias";

#[test]
fn the_module_declares_the_shapes_the_bodies_support() {
    use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};
    let contracts = contracts(None);
    for name in ["flb_sds_increase", "flb_sds_cat", "flb_sds_copy"] {
        let contract = contracts.contract(name).expect(name);
        assert_eq!(
            contract.parameters[0],
            ResourceParameterMode::Owned { nullable: false },
            "{name}"
        );
        assert_eq!(
            contract.result,
            ResourceReturnMode::Reallocated {
                parameter: 0,
                nullable: true
            },
            "{name}"
        );
    }
    for name in ["flb_sds_create", "flb_sds_create_size"] {
        let contract = contracts.contract(name).expect(name);
        assert_eq!(
            contract.result,
            ResourceReturnMode::Owned { nullable: true }
        );
    }
    let trim = contracts.contract("flb_sds_trim").expect("trim");
    assert_eq!(trim.parameters, [ResourceParameterMode::Borrowed]);
    // The header's helpers: every position borrowed, no custody result.
    for name in [
        "flb_sds_len",
        "flb_sds_is_empty",
        "flb_sds_len_set",
        "flb_sds_alloc",
        "flb_sds_avail",
        "flb_sds_cmp",
        "flb_sds_casecmp",
    ] {
        let contract = contracts.contract(name).expect(name);
        assert!(
            contract
                .parameters
                .iter()
                .all(|mode| *mode == ResourceParameterMode::Borrowed),
            "{name}"
        );
        assert_eq!(contract.result, ResourceReturnMode::None, "{name}");
    }
    // The slot movers are withheld from the function map (rule 12x) and held
    // as retaining declarations, `nonnull`.
    // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: `flb_sds_cat_utf8` and
    // `flb_sds_printf` return the slot's pointee (C04.3.6).
    for (name, result) in [
        ("flb_sds_cat_safe", false),
        ("flb_sds_snprintf", false),
        ("flb_sds_cat_utf8", true),
        ("flb_sds_printf", true),
    ] {
        assert!(contracts.contract(name).is_none(), "{name}");
        let declaration = contracts.retaining_contract(name).expect(name);
        assert_eq!(declaration.slot_moves.len(), 1, "{name}");
        assert_eq!(declaration.slot_moves[0].slot, 0, "{name}");
        assert!(!declaration.slot_moves[0].nullable, "{name}");
        assert_eq!(declaration.slot_moves[0].result, result, "{name}");
        assert_eq!(
            declaration.contract.result,
            ResourceReturnMode::None,
            "{name}"
        );
    }
    // Left undeclared for a stated reason (the module's NOT DECLARED).
    assert!(contracts.contract("flb_sds_cat_esc").is_none());
    assert!(contracts.retaining_contract("flb_sds_cat_esc").is_none());
}

#[test]
fn a_reallocated_string_keeps_one_obligation_on_every_outcome() {
    if !clang_available() {
        return;
    }
    // The `tmp` idiom of every reallocator (`src/flb_config_map.c`,
    // `src/flb_signv4.c`): the failure arm releases the kept string, the
    // success arm the grown one.
    for call in [
        "flb_sds_cat(s, \"x\", 1)",
        "flb_sds_copy(s, \"x\", 1)",
        "flb_sds_increase(s, 8)",
    ] {
        let source = format!(
            "int caller(void) {{ flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
             if (!s) return -1; tmp = {call}; if (!tmp) {{ flb_sds_destroy(s); return -1; }} \
             s = tmp; flb_sds_destroy(s); return 0; }}"
        );
        let row = caller(&source);
        assert!(row.safe(), "{source}: {row:?}");
    }
    // Another string as the source.
    let row = caller(
        "int caller(const char *a) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t t; \
         flb_sds_t tmp; if (!s) return -1; t = flb_sds_create(a); \
         if (!t) { flb_sds_destroy(s); return -1; } tmp = flb_sds_cat(s, t, 1); \
         if (!tmp) { flb_sds_destroy(t); flb_sds_destroy(s); return -1; } \
         flb_sds_destroy(t); flb_sds_destroy(tmp); return 0; }",
    );
    assert!(row.safe(), "{row:?}");
}

#[test]
fn the_failure_arm_keeps_the_string_owed() {
    if !clang_available() {
        return;
    }
    // A failure arm that forgets the kept string leaks it: the NULL return
    // left `s` live. A provisional finding over the declaration, never an
    // upstream claim.
    let row = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_cat(s, \"x\", 1); if (!tmp) { return -1; } \
         flb_sds_destroy(tmp); return 0; }",
    );
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{row:?}");
    assert!(row.mentions("Leak"), "{row:?}");
    // `s = flb_sds_cat(s, ...)` drops the only name of the kept string on
    // failure: the same leak.
    let row = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); if (!s) return -1; \
         s = flb_sds_cat(s, \"x\", 1); flb_sds_destroy(s); return 0; }",
    );
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{row:?}");
}

#[test]
fn an_old_name_after_a_reallocation_is_refused() {
    if !clang_available() {
        return;
    }
    let row = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_cat(s, \"x\", 1); \
         if (!tmp) { flb_sds_destroy(s); return -1; } use_str(s); flb_sds_destroy(tmp); return 0; }",
    );
    assert!(row.refused(), "{row:?}");
    // A string that may be NULL at the `nonnull` position is refused.
    let row = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         tmp = flb_sds_cat(s, \"x\", 1); if (!tmp) { flb_sds_destroy(s); return -1; } \
         flb_sds_destroy(tmp); return 0; }",
    );
    assert!(row.refused(), "{row:?}");
}

#[test]
fn a_reallocating_call_handed_its_own_object_again_is_refused() {
    if !clang_available() {
        return;
    }
    // Rule 109: the string itself, a cast of it, an alias of it, in either
    // reallocator with a source, and inside a condition.
    for (source, named) in [
        ("tmp = flb_sds_cat(s, s, 1); if (!tmp)", "`s`"),
        (
            "tmp = flb_sds_cat(s, (const char *) s, 1); if (!tmp)",
            "`s`",
        ),
        ("old = s; tmp = flb_sds_cat(s, old, 1); if (!tmp)", "`old`"),
        ("tmp = flb_sds_copy(s, s, 1); if (!tmp)", "`s`"),
        ("if (!(tmp = flb_sds_cat(s, s, 1)))", "`s`"),
    ] {
        let source = format!(
            "int caller(void) {{ flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
             flb_sds_t old; if (!s) return -1; {source} {{ flb_sds_destroy(s); return -1; }} \
             flb_sds_destroy(tmp); return 0; }}"
        );
        let row = caller(&source);
        assert!(row.refused(), "{source}: {row:?}");
        assert!(
            row.kinds
                .iter()
                .any(|kind| kind.contains(CO_ACTUAL) && kind.contains(named)),
            "{source}: {row:?}"
        );
    }
    // An expression inside the string is refused before the rule is asked.
    let row = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_cat(s, s + 1, 1); \
         if (!tmp) { flb_sds_destroy(s); return -1; } flb_sds_destroy(tmp); return 0; }",
    );
    assert!(row.refused(), "{row:?}");
    // An alias rebound away, and an unevaluated `sizeof` operand, are no
    // co-actual.
    for source in [
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         const char *old; if (!s) return -1; old = s; old = \"y\"; tmp = flb_sds_cat(s, old, 1); \
         if (!tmp) { flb_sds_destroy(s); return -1; } flb_sds_destroy(tmp); return 0; }",
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_increase(s, sizeof (*s)); \
         if (!tmp) { flb_sds_destroy(s); return -1; } flb_sds_destroy(tmp); return 0; }",
    ] {
        let row = caller(source);
        assert!(row.safe(), "{source}: {row:?}");
    }
}

#[test]
fn the_slot_movers_keep_the_slot_and_refuse_what_they_cannot_decide() {
    if !clang_available() {
        return;
    }
    // `flb_sds_cat_safe`'s shapes: tested or discarded result, the slot owes
    // one string either way.
    for source in [
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); if (!s) return -1; \
         if (flb_sds_cat_safe(&s, \"x\", 1) != 0) { flb_sds_destroy(s); return -1; } \
         flb_sds_destroy(s); return 0; }",
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); int ret; if (!s) return -1; \
         ret = flb_sds_cat_safe(&s, \"x\", 1); flb_sds_cat_safe(&s, \"y\", 1); \
         flb_sds_destroy(s); return ret; }",
        // `flb_sds_snprintf` with nothing after the format.
        "int caller(void) { flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
         flb_sds_snprintf(&s, 4, \"x\"); flb_sds_destroy(s); return 0; }",
    ] {
        let row = caller(source);
        assert!(row.safe(), "{source}: {row:?}");
    }
    // A slot that may hold NULL (`nonnull`), the old string handed again
    // (rule 12x amended), and an old alias read after the move.
    let row = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); \
         flb_sds_cat_safe(&s, \"x\", 1); flb_sds_destroy(s); return 0; }",
    );
    assert!(row.refused() && row.mentions(UNDECIDED), "{row:?}");
    let row = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); if (!s) return -1; \
         flb_sds_cat_safe(&s, s, 1); flb_sds_destroy(s); return 0; }",
    );
    assert!(row.refused() && row.mentions(SLOT_ALIAS), "{row:?}");
    let row = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t old; \
         if (!s) return -1; old = s; flb_sds_cat_safe(&s, \"x\", 1); use_str(old); \
         flb_sds_destroy(s); return 0; }",
    );
    assert!(row.refused() && row.mentions(SLOT_ALIAS), "{row:?}");
    // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: `flb_sds_snprintf` with a
    // trailing argument (the borrowed tail), and the two slot movers that
    // return the slot's pointee, discarded.
    for call in [
        "flb_sds_snprintf(&s, 4, \"%d\", 1)",
        "flb_sds_printf(&s, \"x\")",
        "flb_sds_cat_utf8(&s, \"x\", 1)",
    ] {
        let source = format!(
            "int caller(void) {{ flb_sds_t s = flb_sds_create(\"a\"); if (!s) return -1; \
             {call}; flb_sds_destroy(s); return 0; }}"
        );
        let row = caller(&source);
        assert!(row.safe(), "{source}: {row:?}");
    }
}

#[test]
fn the_constructors_and_trim_read_as_owned_and_borrowed() {
    if !clang_available() {
        return;
    }
    let row = caller(
        "int caller(const char *a) { flb_sds_t s = flb_sds_create(a); flb_sds_t t; \
         if (!s) return -1; flb_sds_trim(s); t = flb_sds_create_size(16); \
         if (!t) { flb_sds_destroy(s); return -1; } flb_sds_destroy(t); flb_sds_destroy(s); return 0; }",
    );
    assert!(row.safe(), "{row:?}");
    let row = caller("int caller(const char *a) { flb_sds_t s = flb_sds_create(a); return 0; }");
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{row:?}");
}

#[test]
fn the_header_helpers_hold_beside_their_own_bodies() {
    if !clang_available() {
        return;
    }
    // The header's `static inline` bodies (`flb_sds.h:46-77` at 046accf6,
    // the struct reduced to its two counters) in the caller's own unit, as
    // every includer has them, and `flb_task_running_print`'s use: a sized
    // string whose length is set in place.
    let row = caller(
        "struct flb_sds { unsigned long long len; unsigned long long alloc; char buf[]; };\n\
         static inline size_t flb_sds_len(flb_sds_t s) \
         { return (size_t) ((struct flb_sds *) (s - 16))->len; }\n\
         static inline void flb_sds_len_set(flb_sds_t s, size_t len) \
         { ((struct flb_sds *) (s - 16))->len = len; }\n\
         static inline size_t flb_sds_avail(flb_sds_t s) \
         { struct flb_sds *h = (struct flb_sds *) (s - 16); return (size_t) (h->alloc - h->len); }\n\
         int caller(void) { flb_sds_t s = flb_sds_create_size(64); size_t n; if (!s) return -1; \
         flb_sds_len_set(s, 0); n = flb_sds_len(s) + flb_sds_avail(s); \
         flb_sds_destroy(s); return (int) n; }",
    );
    assert!(row.safe(), "{row:?}");
}

#[test]
fn a_bound_slot_result_reads_as_a_borrow_of_the_slot() {
    if !clang_available() {
        return;
    }
    // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS. Under cfl's former
    // `resource_return_none()` reading a bound result read after the slot's
    // release was `Safe` and one handed back was accused of the slot's leak
    // (this test's FLB-SDS-REALLOC-CONTRACTS form). With
    // `resource_return_slot_pointee(sds)` the bound result is a borrow of the
    // slot: the first is refused and the second is not accused.
    let discarded = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); if (!s) return -1; \
         flb_sds_printf(&s, \"x\"); flb_sds_destroy(s); return 0; }",
    );
    assert!(discarded.safe(), "{discarded:?}");
    let read_after_release = caller(
        "int caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_printf(&s, \"x\"); \
         if (!tmp) { flb_sds_destroy(s); return -1; } flb_sds_destroy(s); use_str(tmp); return 0; }",
    );
    assert!(
        read_after_release.refused() && read_after_release.mentions("interior-borrow-ended"),
        "{read_after_release:?}"
    );
    let handed_back = caller(
        "flb_sds_t caller(void) { flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return 0; tmp = flb_sds_printf(&s, \"x\"); \
         if (!tmp) { flb_sds_destroy(s); return 0; } return tmp; }",
    );
    assert!(handed_back.refused(), "{handed_back:?}");
}

#[test]
fn tolerant_realloc_co_actuals_are_admitted_while_unsafe_uses_stay_refused() {
    if !clang_available() {
        return;
    }
    // Card REALLOC-CO-ACTUAL-TOLERANT-CALLEES (rule 109):
    // - `cfl_sds_cat_tol` declares `resource_realloc_reads_before_free(str)` and
    //   `resource_realloc_reads_before_free(len)` (tolerates a source inside `s`).
    // - `flb_sds_inc_tol` declares `resource_realloc_reads_before_free(len)`
    //   (scalar length evaluated before the call, e.g. `n - flb_sds_alloc(s)`).
    // - `flb_sds_cat_len_only` declares `resource_realloc_reads_before_free(len)`
    //   ONLY: scalar `len` mentioning `s` is admitted, while pointer `str`
    //   naming `s` stays refused fail-closed.
    // All `usize` positions use `size_t` (spelled `__SIZE_TYPE__` in PRELUDE)
    // for LLP64/LP64 parity.
    let extra = "\
module contract;
extern fn cfl_sds_cat_tol(s: ptr<mut, u8>, str: ptr<const, u8>, len: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nonnull);
    ensures normal resource_borrowed(str);
    ensures normal resource_borrowed(len);
    ensures normal resource_realloc_reads_before_free(str);
    ensures normal resource_realloc_reads_before_free(len);
    ensures normal resource_return_reallocated(s, nullable);
};
extern fn flb_sds_inc_tol(s: ptr<mut, u8>, len: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nonnull);
    ensures normal resource_borrowed(len);
    ensures normal resource_realloc_reads_before_free(len);
    ensures normal resource_return_reallocated(s, nullable);
};
extern fn flb_sds_cat_len_only(s: ptr<mut, u8>, str: ptr<const, u8>, len: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nonnull);
    ensures normal resource_borrowed(str);
    ensures normal resource_borrowed(len);
    ensures normal resource_realloc_reads_before_free(len);
    ensures normal resource_return_reallocated(s, nullable);
};
";
    let decls = "\
flb_sds_t cfl_sds_cat_tol(flb_sds_t s, const char *str, int len);
flb_sds_t flb_sds_inc_tol(flb_sds_t s, size_t len);
flb_sds_t flb_sds_cat_len_only(flb_sds_t s, const char *str, int len);
size_t flb_sds_alloc(flb_sds_t s);
size_t flb_sds_len(flb_sds_t s);
";

    // Positive: tolerant pointer co-actual (direct, cast, and alias).
    for call in [
        "tmp = cfl_sds_cat_tol(s, s, 1);",
        "tmp = cfl_sds_cat_tol(s, (const char *) s, 1);",
        "old = s; tmp = cfl_sds_cat_tol(s, old, 1);",
    ] {
        let source = format!(
            "{decls}\n\
             int caller(void) {{ flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
             flb_sds_t old; if (!s) return -1; {call} \
             if (!tmp) {{ flb_sds_destroy(s); return -1; }} flb_sds_destroy(tmp); return 0; }}"
        );
        let row = caller_with(&source, Some(extra));
        assert!(row.safe(), "{call}: {row:?}");
    }

    // Positive: tolerant scalar position (`flb_sds_inc_tol(s, flb_sds_alloc(s))`).
    let scalar_tol = format!(
        "{decls}\n\
         int caller(void) {{ flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_inc_tol(s, flb_sds_alloc(s)); \
         if (!tmp) {{ flb_sds_destroy(s); return -1; }} flb_sds_destroy(tmp); return 0; }}"
    );
    let row = caller_with(&scalar_tol, Some(extra));
    assert!(row.safe(), "tolerant scalar co-actual: {row:?}");

    // Negative: without `resource_realloc_reads_before_free`, scalar co-actual
    // on `flb_sds_increase` stays refused fail-closed.
    let scalar_unannotated = format!(
        "{decls}\n\
         int caller(void) {{ flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_increase(s, flb_sds_alloc(s)); \
         if (!tmp) {{ flb_sds_destroy(s); return -1; }} flb_sds_destroy(tmp); return 0; }}"
    );
    let row = caller_with(&scalar_unannotated, Some(extra));
    assert!(
        row.refused() && row.mentions(CO_ACTUAL),
        "unannotated scalar co-actual must stay refused: {row:?}"
    );

    // Negative: partial tolerance (`len` tolerant, `str` unannotated) still
    // refuses `str` aliasing `s`.
    let partial_refused = format!(
        "{decls}\n\
         int caller(void) {{ flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = flb_sds_cat_len_only(s, s, 1); \
         if (!tmp) {{ flb_sds_destroy(s); return -1; }} flb_sds_destroy(tmp); return 0; }}"
    );
    let row = caller_with(&partial_refused, Some(extra));
    assert!(
        row.refused() && row.mentions(CO_ACTUAL),
        "unannotated pointer co-actual must stay refused: {row:?}"
    );

    // Negative: post-call use-after-realloc of `s` or `old` after a tolerant
    // reallocating call stays refused.
    let uaf_old = format!(
        "{decls}\n\
         int caller(void) {{ flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         flb_sds_t old; if (!s) return -1; old = s; tmp = cfl_sds_cat_tol(s, old, 1); \
         if (!tmp) {{ flb_sds_destroy(s); return -1; }} use_str(old); \
         flb_sds_destroy(tmp); return 0; }}"
    );
    let row = caller_with(&uaf_old, Some(extra));
    assert!(
        row.refused(),
        "post-call use of old alias must stay refused: {row:?}"
    );

    // Negative: failure arm forgetting to destroy `s` after a tolerant call
    // still flags Leak (`Unsafe`).
    let leak_fail = format!(
        "{decls}\n\
         int caller(void) {{ flb_sds_t s = flb_sds_create_size(8); flb_sds_t tmp; \
         if (!s) return -1; tmp = cfl_sds_cat_tol(s, s, 1); \
         if (!tmp) {{ return -1; }} flb_sds_destroy(tmp); return 0; }}"
    );
    let row = caller_with(&leak_fail, Some(extra));
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{row:?}");
    assert!(row.mentions("Leak"), "{row:?}");
}
