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

//! Card FQ-30, follow-up OUT-SLOT-CALL-GLOBAL-REACH (gateway rule 11ra).
//!
//! Rule 11r(8) kept a bound out slot across a call none of whose actuals may
//! designate caller memory. `static char *g; static void reset(void) { g =
//! 0; }` breaks that: `*buf = data; reset();` keeps no slot when the caller
//! passes `&g`. Rule 11ra classifies every function a call names: bodiless
//! (premise P-BORROW-FRAME for out slots) and global-free bodies keep the
//! slot; a body that writes, takes the address of or reads a pointer from a
//! non-automatic object, a `static` local, an indirect call and a callback
//! designator of such a body poison it.
//!
//! Every case records its entry function's complete diagnostic vector and
//! status in `locks/out_slot_call_global_reach.verdicts.lock`. The fixtures
//! use a generic `x_*` surface: `Safe` here is `Safe` over synthetic trusted
//! test assumptions and promotes nothing.

use std::collections::BTreeMap;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_memset(d: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(c); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn x_peek(q: u32) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(q);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n); void x_free(void *p); \
void *x_memset(void *d, int c, __SIZE_TYPE__ n); int x_peek(unsigned int q); \
static char *g; static int level;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "out_slot_call_global_reach.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent out-slot global-reach test: {reason}");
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

/// A caller that hands `r` its own local slot and releases what it gets.
const CALLER: &str = "int w(void) {\n char *b;\n if (r(&b) != 0) return -1;\n x_free(b);\n \
                      return 0;\n }";

/// `r` binds its slot, then runs `call`; `helpers` precede it.
fn slot_then(helpers: &str, call: &str) -> String {
    format!(
        "{helpers}\nstatic int r(char **buf) {{\n char *data = x_alloc(8);\n \
         if (!data) {{\n return -1;\n }} *buf = data;\n {call}\n return 0;\n }} {CALLER}"
    )
}

const RESET: &str = "static void reset(void) {\n g = 0;\n }";

/// `(case id, entry, body)`: the entry's status and diagnostics are locked.
fn cases() -> Vec<(&'static str, &'static str, String)> {
    let reset = slot_then(RESET, "reset();");
    vec![
        // -- Poisoned: a named function may write a non-automatic object --
        ("reset_writes_file_scope", "r", reset.clone()),
        ("reset_writes_file_scope_caller", "w", reset),
        (
            "transitive_writer",
            "r",
            slot_then(
                &format!("{RESET}\nstatic void outer(int k) {{\n if (k) reset();\n }}"),
                "outer(1);",
            ),
        ),
        (
            "indirect_call_in_helper",
            "r",
            slot_then(
                &format!("{RESET}\nstatic void run(void (*cb)(void)) {{\n cb();\n }}"),
                "run(reset);",
            ),
        ),
        (
            "callback_designator_of_a_writer",
            "r",
            slot_then(
                &format!(
                    "{RESET}\nstatic int pick(void (*cb)(void), int k) {{\n return k + (cb != 0);\n }}"
                ),
                "pick(reset, 1);",
            ),
        ),
        (
            "static_local_write",
            "r",
            slot_then(
                "static int tick(void) {\n static int n;\n n++;\n return n;\n }",
                "tick();",
            ),
        ),
        (
            "pointer_global_read",
            "r",
            slot_then("static int peek(void) {\n return g != 0;\n }", "peek();"),
        ),
        (
            "address_of_file_scope",
            "r",
            slot_then(
                "static void zero(void) {\n x_memset(&g, 0, sizeof g);\n }",
                "zero();",
            ),
        ),
        // -- Kept: bodiless or global-free callees, unbound slots --
        (
            "global_free_helper",
            "r",
            slot_then("static int pure(int k) {\n return k + 1;\n }", "pure(1);"),
        ),
        (
            "global_free_helper_caller",
            "w",
            slot_then("static int pure(int k) {\n return k + 1;\n }", "pure(1);"),
        ),
        (
            "pointer_free_global_read",
            "r",
            slot_then(
                "static int check(int l) {\n return level >= l;\n }",
                "check(2);",
            ),
        ),
        (
            "transitive_global_free",
            "r",
            slot_then(
                "static int pure(int k) {\n return k + 1;\n }\n\
                 static int twice(int k) {\n return pure(pure(k)) + x_peek(1u);\n }",
                "twice(1);",
            ),
        ),
        ("bodiless_scalar_call", "r", slot_then("", "x_peek(1u);")),
        (
            "writer_before_the_slot_store",
            "r",
            format!(
                "{RESET}\nstatic int r(char **buf) {{\n char *data = x_alloc(8);\n \
                 if (!data) {{\n return -1;\n }} reset();\n *buf = data;\n return 0;\n }} {CALLER}"
            ),
        ),
        (
            "writer_on_the_unwritten_path",
            "r",
            format!(
                "{RESET}\nstatic int r(char **buf) {{\n char *data = x_alloc(8);\n \
                 if (!data) {{\n reset();\n return -1;\n }} *buf = data;\n return 0;\n }} {CALLER}"
            ),
        ),
    ]
}

const REFUSED: &[&str] = &["unsupported:store through `*buf` without an out-parameter contract"];
const CALLER_REFUSED: &[&str] = &[
    "unknown_alias:b",
    "unsupported:call to uncontracted function `r` in branch condition",
];

/// The expected row of each case, in [`cases`] order.
const EXPECTED: &[(&str, &str, &[&str])] = &[
    ("reset_writes_file_scope", "Unknown", REFUSED),
    ("reset_writes_file_scope_caller", "Unknown", CALLER_REFUSED),
    ("transitive_writer", "Unknown", REFUSED),
    // `run`'s own summary does not validate (an indirect call), so `r` also
    // keeps the uncontracted call; the reach reading refuses it besides.
    (
        "indirect_call_in_helper",
        "Unknown",
        &[
            "unsupported:call to uncontracted function `run`",
            "unsupported:store through `*buf` without an out-parameter contract",
        ],
    ),
    ("callback_designator_of_a_writer", "Unknown", REFUSED),
    ("static_local_write", "Unknown", REFUSED),
    ("pointer_global_read", "Unknown", REFUSED),
    ("address_of_file_scope", "Unknown", REFUSED),
    ("global_free_helper", "Safe", &[]),
    ("global_free_helper_caller", "Safe", &[]),
    ("pointer_free_global_read", "Safe", &[]),
    ("transitive_global_free", "Safe", &[]),
    ("bodiless_scalar_call", "Safe", &[]),
    ("writer_before_the_slot_store", "Safe", &[]),
    ("writer_on_the_unwritten_path", "Safe", &[]),
];

fn entry_outcome(entry: &str, body: &str) -> (String, Vec<String>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    let function = program(&result)
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("no row for `{entry}`"));
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (format!("{:?}", function.status), keys)
}

#[test]
fn every_case_reads_its_expected_row() {
    if !clang_available() {
        return;
    }
    let cases = cases();
    assert_eq!(cases.len(), EXPECTED.len());
    let mut mismatches = Vec::new();
    for ((id, entry, body), (expected_id, status, keys)) in cases.iter().zip(EXPECTED) {
        assert_eq!(id, expected_id);
        let measured = entry_outcome(entry, body);
        let expected = (
            (*status).to_owned(),
            keys.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>(),
        );
        if measured != expected {
            mismatches.push(format!(
                "{id}: measured {measured:?}, expected {expected:?}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("out_slot_call_global_reach.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("out_slot_call_global_reach");
    for (id, entry, body) in cases() {
        let full_source = format!("{DECLARATIONS}\n{body}");
        let (verdict, diagnostics) = entry_outcome(entry, &body);
        session.record(
            id,
            entry,
            "out_slot_call_global_reach",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), 15);
    session.verify_or_emit(include_str!(
        "locks/out_slot_call_global_reach.verdicts.lock"
    ));
}

fn has_borrow_frame_premise(result: &UnrestrictedLegacyResult, function: &str) -> bool {
    let row = program(result)
        .functions
        .get(function)
        .unwrap_or_else(|| panic!("no row for `{function}`"));
    row.rule_obligations
        .premises
        .iter()
        .any(|carriage| carriage.rule == "11ra" && carriage.name.contains("P-BORROW-FRAME"))
}

fn analyze_fixture(entry: &str, body: &str, extra_contracts: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    let combined = if extra_contracts.is_empty() {
        CONTRACTS.to_owned()
    } else {
        format!("{CONTRACTS}\n{extra_contracts}")
    };
    let loaded = load_resource_contract_sources(&BTreeMap::from([(
        "out_slot_call_global_reach.qv".to_owned(),
        combined,
    )]))
    .expect("the synthetic contracts load");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &loaded,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    result
}

/// Card OUT-SLOT-CALL-GLOBAL-REACH-PREMISE-LISTING: `P-BORROW-FRAME` for out
/// slots (rule `11ra`) appears in `rule_obligations.premises` when and only
/// when a validated bound out slot survives a call resting on a bodiless
/// function (directly or through a global-free helper's closure), and is
/// attributed to in-unit callers whose derivation reads that summary.
#[test]
fn borrow_frame_premise_listed_when_and_only_when_used() {
    if !clang_available() {
        return;
    }

    // Positive 1: direct call to bodiless `x_peek` after `*buf = data` (exit-specific
    // relational summary + 12s(2) row for `r`, and attributed to caller `w`,
    // NOT to an unrelated function `u` in the same translation unit).
    let bodiless_tu = format!(
        "{}\nint u(void) {{\n char *p = x_alloc(8);\n if (!p) return -1;\n x_free(p);\n return 0;\n }}",
        slot_then("", "x_peek(1u);")
    );
    let r_direct = analyze_fixture("r", &bodiless_tu, "");
    assert!(matches!(r_direct, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        has_borrow_frame_premise(&r_direct, "r"),
        "r keeps bound *buf across bodiless x_peek: must list P-BORROW-FRAME"
    );
    let w_direct = analyze_fixture("w", &bodiless_tu, "");
    assert!(matches!(w_direct, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        has_borrow_frame_premise(&w_direct, "w"),
        "caller w reads r's inferred summary: must list P-BORROW-FRAME"
    );
    let u_direct = analyze_fixture("u", &bodiless_tu, "");
    assert!(matches!(u_direct, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        !has_borrow_frame_premise(&u_direct, "u"),
        "unrelated function u in the same TU must not list P-BORROW-FRAME"
    );

    // Positive 2: global-free helper `twice` whose closure calls bodiless `x_peek`.
    let transitive_body = slot_then(
        "static int pure(int k) {\n return k + 1;\n }\n\
         static int twice(int k) {\n return pure(pure(k)) + x_peek(1u);\n }",
        "twice(1);",
    );
    let r_trans = analyze_fixture("r", &transitive_body, "");
    assert!(matches!(r_trans, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        has_borrow_frame_premise(&r_trans, "r"),
        "r keeps bound *buf across global-free twice reaching bodiless x_peek"
    );
    let w_trans = analyze_fixture("w", &transitive_body, "");
    assert!(matches!(w_trans, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        has_borrow_frame_premise(&w_trans, "w"),
        "caller w reads r's summary resting on transitive bodiless x_peek"
    );

    // Positive 3: W4 every-exit Out summary (always writes `*buf`, then calls bodiless `x_peek`).
    let w4_out_body = "\
        static void fill(char **buf) {\n char *data = x_alloc(8);\n *buf = data;\n x_peek(1u);\n }\n\
        int w(void) {\n char *b;\n fill(&b);\n x_free(b);\n return 0;\n }";
    let fill_res = analyze_fixture("fill", w4_out_body, "");
    assert!(matches!(fill_res, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        has_borrow_frame_premise(&fill_res, "fill"),
        "W4 Out function fill keeping *buf across x_peek must list P-BORROW-FRAME"
    );
    let w_fill = analyze_fixture("w", w4_out_body, "");
    assert!(matches!(w_fill, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        has_borrow_frame_premise(&w_fill, "w"),
        "caller w reading W4 Out summary of fill must list P-BORROW-FRAME"
    );

    // Positive 4: declared `resource_out` contract on `fill_decl` keeping `*buf` across `x_peek`.
    let declared_out_contract = "\
        extern fn fill_decl(buf: ptr<mut, ptr<mut, u8>>) -> unit\n\
        contract { requires resource_contract_v1;\n\
                   ensures normal resource_out(buf, nullable);\n\
                   ensures normal resource_return_none(); };";
    let declared_out_body = "\
        void fill_decl(char **buf) {\n char *data = x_alloc(8);\n *buf = data;\n x_peek(1u);\n }";
    let decl_res = analyze_fixture("fill_decl", declared_out_body, declared_out_contract);
    assert!(matches!(decl_res, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        has_borrow_frame_premise(&decl_res, "fill_decl"),
        "declared resource_out body keeping *buf across x_peek must list P-BORROW-FRAME"
    );

    // Negative 1: pure global-free helper (calls no bodiless function).
    let pure_body = slot_then("static int pure(int k) {\n return k + 1;\n }", "pure(1);");
    let r_pure = analyze_fixture("r", &pure_body, "");
    assert!(matches!(r_pure, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        !has_borrow_frame_premise(&r_pure, "r"),
        "pure global-free helper needs no P-BORROW-FRAME"
    );
    let w_pure = analyze_fixture("w", &pure_body, "");
    assert!(matches!(w_pure, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        !has_borrow_frame_premise(&w_pure, "w"),
        "caller of pure global-free helper needs no P-BORROW-FRAME"
    );

    // Negative 2: pointer-free global read helper (calls no bodiless function).
    let read_body = slot_then(
        "static int check(int l) {\n return level >= l;\n }",
        "check(2);",
    );
    let r_read = analyze_fixture("r", &read_body, "");
    assert!(matches!(r_read, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        !has_borrow_frame_premise(&r_read, "r"),
        "pointer-free global read helper needs no P-BORROW-FRAME"
    );

    // Negative 3: bodiless call BEFORE `*buf = data` (slot not yet bound).
    let before_body = format!(
        "static int r(char **buf) {{\n char *data = x_alloc(8);\n \
         if (!data) {{\n return -1;\n }} x_peek(1u);\n *buf = data;\n return 0;\n }} {CALLER}"
    );
    let r_before = analyze_fixture("r", &before_body, "");
    assert!(matches!(r_before, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        !has_borrow_frame_premise(&r_before, "r"),
        "bodiless call before slot is bound must not list P-BORROW-FRAME"
    );

    // Negative 4: bodiless call on the unwritten path only (slot not bound there).
    let unwritten_body = format!(
        "static int r(char **buf) {{\n char *data = x_alloc(8);\n \
         if (!data) {{\n x_peek(1u);\n return -1;\n }} *buf = data;\n return 0;\n }} {CALLER}"
    );
    let r_unwritten = analyze_fixture("r", &unwritten_body, "");
    assert!(matches!(r_unwritten, UnrestrictedLegacyResult::Safe(_)));
    assert!(
        !has_borrow_frame_premise(&r_unwritten, "r"),
        "bodiless call on unwritten path must not list P-BORROW-FRAME"
    );

    // Negative 5: poisoned call (`reset()` writes file-scope `g`, falls back to Unknown).
    let poisoned_body = slot_then(RESET, "reset();");
    let r_poison = analyze_fixture("r", &poisoned_body, "");
    assert!(matches!(r_poison, UnrestrictedLegacyResult::Unknown { .. }));
    assert!(
        !has_borrow_frame_premise(&r_poison, "r"),
        "poisoned fallback row must not list P-BORROW-FRAME"
    );
}
