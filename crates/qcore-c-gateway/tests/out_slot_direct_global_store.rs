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

//! Card OUT-SLOT-DIRECT-GLOBAL-STORE: a direct by-name mention of a
//! non-automatic object (file-scope, block-scope `static`, or block-scope
//! `extern`) other than a pointer-free read in the slot's own body poisons
//! every bound sanctioned out slot.
//!
//! Found by FQ-30: in `static char *g; static int r(char **buf) { char *data =
//! x_alloc(8); if (!data) return -1; *buf = data; g = 0; return 0; }` no call
//! follows `*buf = data`, yet `r`'s own body writes `g`, which a caller may
//! pass as the slot (`r(&g)`).
//!
//! Every case records its entry function's complete diagnostic vector and
//! status in `locks/out_slot_direct_global_store.verdicts.lock`. The fixtures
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
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n); void x_free(void *p); \
struct rec { int k; }; \
static char *g; static int level; static struct rec g_rec; static int g_arr[4]; \
extern char *ext_g;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "out_slot_direct_global_store.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent out-slot direct-global-store test: {reason}");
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

/// `r` binds its slot, then runs `after`; `decls` precede the allocation.
fn slot_then(decls: &str, after: &str) -> String {
    format!(
        "static int r(char **buf) {{\n {decls}\n char *data = x_alloc(8);\n \
         if (!data) {{\n return -1;\n }} *buf = data;\n {after}\n return 0;\n }} {CALLER}"
    )
}

/// `(case id, entry, body)`: the entry's status and diagnostics are locked.
fn cases() -> Vec<(&'static str, &'static str, String)> {
    let fq30_probe = slot_then("", "g = 0;");
    vec![
        // -- Poisoned: direct non-automatic mention after binding the slot --
        ("file_scope_null_store", "r", fq30_probe.clone()),
        ("file_scope_null_store_caller", "w", fq30_probe),
        ("file_scope_scalar_store", "r", slot_then("", "level = 1;")),
        ("file_scope_increment", "r", slot_then("", "level++;")),
        (
            "file_scope_address_of",
            "r",
            slot_then("", "char **p = &g;\n (void)p;"),
        ),
        (
            "static_local_increment",
            "r",
            slot_then("static int n;", "n++;"),
        ),
        (
            "block_extern_store",
            "r",
            slot_then("extern char *ext_g;", "ext_g = 0;"),
        ),
        (
            "pointer_global_read",
            "r",
            slot_then("", "if (g != 0) {\n return 0;\n }"),
        ),
        (
            "file_scope_member_store",
            "r",
            slot_then("", "g_rec.k = 1;"),
        ),
        (
            "file_scope_array_store",
            "r",
            slot_then("", "g_arr[0] = 1;"),
        ),
        (
            "file_scope_same_line_store",
            "r",
            format!(
                "static int r(char **buf) {{\n char *data = x_alloc(8);\n \
                 if (!data) {{\n return -1;\n }} *buf = data; g = 0;\n return 0;\n }} {CALLER}"
            ),
        ),
        // -- Kept: pointer-free reads, automatic locals, stores before/off-path --
        (
            "pointer_free_global_read",
            "r",
            slot_then("", "if (level > 0) {\n return 0;\n }"),
        ),
        (
            "pointer_free_global_read_caller",
            "w",
            slot_then("", "if (level > 0) {\n return 0;\n }"),
        ),
        (
            "automatic_local_store",
            "r",
            slot_then("int local = 0;", "local = 1;\n local++;"),
        ),
        (
            "store_before_the_slot_store",
            "r",
            format!(
                "static int r(char **buf) {{\n char *data = x_alloc(8);\n \
                 if (!data) {{\n return -1;\n }} g = 0;\n *buf = data;\n return 0;\n }} {CALLER}"
            ),
        ),
        (
            "store_on_the_unwritten_path",
            "r",
            format!(
                "static int r(char **buf) {{\n char *data = x_alloc(8);\n \
                 if (!data) {{\n g = 0;\n return -1;\n }} *buf = data;\n return 0;\n }} {CALLER}"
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
    ("file_scope_null_store", "Unknown", REFUSED),
    ("file_scope_null_store_caller", "Unknown", CALLER_REFUSED),
    ("file_scope_scalar_store", "Unknown", REFUSED),
    (
        "file_scope_increment",
        "Unknown",
        &[
            "unsupported:store through `*buf` without an out-parameter contract",
            "unsupported:unmodeled increment or decrement expression",
        ],
    ),
    (
        "file_scope_address_of",
        "Unknown",
        &[
            "unsupported:store through `*buf` without an out-parameter contract",
            "unsupported:unsupported assignment expression",
        ],
    ),
    ("static_local_increment", "Unknown", REFUSED),
    ("block_extern_store", "Unknown", REFUSED),
    ("pointer_global_read", "Unknown", REFUSED),
    (
        "file_scope_member_store",
        "Unknown",
        &[
            "unsupported:indirect memory access is outside the resource projection",
            "unsupported:store through `*buf` without an out-parameter contract",
        ],
    ),
    (
        "file_scope_array_store",
        "Unknown",
        &[
            "unknown_alias:g_arr",
            "unsupported:store through `*buf` without an out-parameter contract",
        ],
    ),
    ("file_scope_same_line_store", "Unknown", REFUSED),
    ("pointer_free_global_read", "Safe", &[]),
    ("pointer_free_global_read_caller", "Safe", &[]),
    ("automatic_local_store", "Safe", &[]),
    ("store_before_the_slot_store", "Safe", &[]),
    ("store_on_the_unwritten_path", "Safe", &[]),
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
        verdict_lock::canonical_contracts_sha256(&[("out_slot_direct_global_store.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("out_slot_direct_global_store");
    for (id, entry, body) in cases() {
        let full_source = format!("{DECLARATIONS}\n{body}");
        let (verdict, diagnostics) = entry_outcome(entry, &body);
        session.record(
            id,
            entry,
            "out_slot_direct_global_store",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), 16);
    session.verify_or_emit(include_str!(
        "locks/out_slot_direct_global_store.verdicts.lock"
    ));
}
