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

//! Card CB-1 (gateway rule 74q): a refused store through an unsanctioned out
//! slot withholds every live identity the stored value may be, a binding the
//! join widened past eight sites included.
//!
//! Fluent Bit's `cm_utils_variant_convert` (26af7778) assigns a fresh variant
//! to `tmp` on some twenty branches and ends `*output_value = tmp; return
//! FLB_TRUE;`. The join widened `tmp` (targets cleared), so the refused
//! hand-on rule (W44) withdrew nothing and the exit accused every live site:
//! a provisional `Unsafe` resting on the refused store's undecided effect.
//! The `widened_*` cases are that shape with nine or ten `x_alloc` arms.
//!
//! Every case records its entry function's **complete** diagnostic vector and
//! status in `locks/unsanctioned_store_sink.verdicts.lock`, so a rule that
//! dropped a leak it should keep fails. The controls: a leak acquired after
//! the store, a second release, an unstored live object beside a known
//! binding, a caller that drops what a declared disposition delivers, and two
//! leak-on-error shapes after the Fluent Bit true positives
//! (`metrics_add_kvlist`, `process_label_modification_kvlist_setting`). The
//! fixtures use a generic `x_*` surface: `Safe` here is `Safe` over synthetic
//! trusted test assumptions and promotes nothing.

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
extern fn x_conv(i: i32, o: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(i);\n\
           ensures normal resource_on_return(ne, 0, resource_out(o, nullable));\n\
           ensures normal resource_on_return(eq, 0, resource_borrowed(o));\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "char *x_alloc(__SIZE_TYPE__ n); void x_free(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "unsanctioned_store_sink.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent unsanctioned-store test: {reason}");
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
        LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
        LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}"),
    }
}

/// `n` arms, each assigning a fresh `x_alloc` result to `t`; the last arm
/// runs `otherwise` and returns 0 with `t` untouched (still null).
fn arms(n: usize, otherwise: &str) -> String {
    let mut text = String::new();
    for k in 1..=n {
        text.push_str(&format!("if (i == {k}) {{ t = x_alloc({k}); }} else "));
    }
    text.push_str(&format!("{{ {otherwise}return 0; }} "));
    text
}

/// A converter `NAME` with `n` arms ending `*o = t; TAIL return 1;`.
fn converter(name: &str, n: usize, prefix: &str, tail: &str) -> String {
    converter_else(name, n, prefix, "", tail)
}

fn converter_else(name: &str, n: usize, prefix: &str, otherwise: &str, tail: &str) -> String {
    format!(
        "int {name}(int i, char **o) {{ char *t = 0; {prefix}{} *o = t; {tail}return 1; }}",
        arms(n, otherwise)
    )
}

/// `(case id, entry, body)`: the entry's status and diagnostics are locked.
fn cases() -> Vec<(&'static str, &'static str, String)> {
    let caller = "int w(void) { char *b; if (x_conv(1, &b) == 0) return -1; x_free(b); return 0; }";
    let dropper = "int d(void) { char *b; if (x_conv(1, &b) == 0) return -1; return 0; }";
    vec![
        // The repaired shape: an undeclared converter, nine and ten arms.
        (
            "widened_09_undeclared",
            "y_conv",
            converter("y_conv", 9, "", ""),
        ),
        (
            "widened_10_undeclared",
            "y_conv",
            converter("y_conv", 10, "", ""),
        ),
        // The same body under the declared disposition (cm_utils.qv's shape):
        // the relational row does not validate a widened body, and the
        // ordinary reading refuses the store instead of accusing.
        (
            "widened_09_declared",
            "x_conv",
            format!("{} {caller}", converter("x_conv", 9, "", "")),
        ),
        // Below the widening bound the refused hand-on rule already withdrew
        // the stored site; the declared row even validates.
        (
            "known_08_undeclared",
            "y_conv",
            converter("y_conv", 8, "", ""),
        ),
        (
            "known_08_declared",
            "x_conv",
            format!("{} {caller}", converter("x_conv", 8, "", "")),
        ),
        (
            "known_02_undeclared",
            "y_conv",
            converter("y_conv", 2, "", ""),
        ),
        // Callers read the declaration, not the body: a caller that releases
        // the delivered object is Safe, one that drops it leaks in the caller.
        (
            "caller_releases_delivery",
            "w",
            format!("{} {caller}", converter("x_conv", 9, "", "")),
        ),
        (
            "caller_drops_delivery",
            "d",
            format!("{} {dropper}", converter("x_conv", 9, "", "")),
        ),
        // Controls inside the converter.
        // A leak acquired after the store was not live at it: kept.
        (
            "control_leak_after_store",
            "y_conv",
            converter("y_conv", 9, "", "char *z = x_alloc(1); if (!z) return 0; "),
        ),
        // A second release on a path through the refused store: kept (the
        // refusal's poisoning makes a release after the store unreadable, so
        // the second release precedes it).
        (
            "control_double_release_kept",
            "y_conv",
            converter(
                "y_conv",
                9,
                "char *z = x_alloc(1); if (!z) return 0; x_free(z); x_free(z); ",
                "",
            ),
        ),
        // A known binding withholds only its own target: the unstored live
        // object keeps its leak.
        (
            "control_known_binding_other_leak",
            "y_conv",
            converter("y_conv", 2, "char *z = x_alloc(1); if (!z) return 0; ", ""),
        ),
        // An unstored live object leaked on a path that avoids the store
        // (the last arm returns holding `z`): kept.
        (
            "control_unstored_leak_off_the_store_path",
            "y_conv",
            converter("y_conv", 9, "char *z = x_alloc(1); if (!z) return 0; ", ""),
        ),
        // The stated collateral: an unknown binding may be any live object,
        // so an unstored live object reaching the store is withheld too
        // (Unknown, never Safe); the last arm releases it.
        (
            "collateral_widened_other_live",
            "y_conv",
            converter_else(
                "y_conv",
                9,
                "char *z = x_alloc(1); if (!z) return 0; ",
                "x_free(z); ",
                "",
            ),
        ),
        // A store of the null constant or of an untracked value hands on
        // nothing; the refusal stays the leaf.
        (
            "null_store",
            "y_conv",
            "int y_conv(char **o) { *o = 0; return 1; }".to_owned(),
        ),
        (
            "untracked_store",
            "y_conv",
            "int y_conv(char **o, char *q) { *o = q; return 1; }".to_owned(),
        ),
        // The Fluent Bit true positives' shapes (no store through a slot):
        // `metrics_add_kvlist` returns -1 holding `tmp_kvlist` after a failed
        // insert; `process_label_modification_kvlist_setting` returns -1
        // holding `kv_node` after a failed record-accessor create.
        (
            "tp_otel_envelope_insert_failure",
            "m",
            "int m(int ret) { char *tmp = x_alloc(8); if (!tmp) return -1; \
             if (ret != 0) return -1; x_free(tmp); return 0; }"
                .to_owned(),
        ),
        (
            "tp_labels_ra_create_failure",
            "m",
            "struct kv { char *ra; }; int m(void) { struct kv *node = (struct kv *) x_alloc(8); \
             if (!node) return -1; node->ra = 0; if (node->ra == 0) return -1; \
             x_free(node); return 0; }"
                .to_owned(),
        ),
    ]
}

/// The locked expectations, also asserted here so a failure names the case.
const EXPECTED: &[(&str, &str, &[&str])] = &[
    (
        "widened_09_undeclared",
        "Unknown",
        &[
            "unsupported:alias set exceeded 8 targets and was widened",
            "unsupported:store through `*o` without an out-parameter contract",
        ],
    ),
    (
        "widened_10_undeclared",
        "Unknown",
        &[
            "unsupported:alias set exceeded 8 targets and was widened",
            "unsupported:store through `*o` without an out-parameter contract",
        ],
    ),
    (
        "widened_09_declared",
        "Unknown",
        &[
            "unsupported:alias set exceeded 8 targets and was widened",
            "unsupported:store through `*o` without an out-parameter contract",
        ],
    ),
    (
        "known_08_undeclared",
        "Unknown",
        &["unsupported:store through `*o` without an out-parameter contract"],
    ),
    ("known_08_declared", "Safe", &[]),
    (
        "known_02_undeclared",
        "Unknown",
        &["unsupported:store through `*o` without an out-parameter contract"],
    ),
    ("caller_releases_delivery", "Safe", &[]),
    ("caller_drops_delivery", "Unsafe", &["leak"]),
    (
        "control_leak_after_store",
        "Unsafe",
        &[
            "leak",
            "unsupported:alias set exceeded 8 targets and was widened",
            "unsupported:store through `*o` without an out-parameter contract",
        ],
    ),
    (
        "control_double_release_kept",
        "Unsafe",
        &[
            "double_release",
            "unsupported:alias set exceeded 8 targets and was widened",
            "unsupported:store through `*o` without an out-parameter contract",
        ],
    ),
    (
        "control_known_binding_other_leak",
        "Unsafe",
        &[
            "leak",
            "unsupported:store through `*o` without an out-parameter contract",
        ],
    ),
    (
        "control_unstored_leak_off_the_store_path",
        "Unsafe",
        &[
            "leak",
            "unsupported:alias set exceeded 8 targets and was widened",
            "unsupported:store through `*o` without an out-parameter contract",
        ],
    ),
    (
        "collateral_widened_other_live",
        "Unknown",
        &[
            "unsupported:alias set exceeded 8 targets and was widened",
            "unsupported:store through `*o` without an out-parameter contract",
        ],
    ),
    (
        "null_store",
        "Unknown",
        &["unsupported:store through `*o` without an out-parameter contract"],
    ),
    (
        "untracked_store",
        "Unknown",
        &["unsupported:store through `*o` without an out-parameter contract"],
    ),
    ("tp_otel_envelope_insert_failure", "Unsafe", &["leak"]),
    ("tp_labels_ra_create_failure", "Unsafe", &["leak"]),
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
    for ((id, entry, body), (expected_id, status, keys)) in cases.iter().zip(EXPECTED) {
        assert_eq!(id, expected_id);
        let measured = entry_outcome(entry, body);
        let expected = (
            (*status).to_owned(),
            keys.iter().map(|key| (*key).to_owned()).collect::<Vec<_>>(),
        );
        assert_eq!(measured, expected, "{id}\n{body}");
    }
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("unsanctioned_store_sink.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("unsanctioned_store_sink");
    for (id, entry, body) in cases() {
        let full_source = format!("{DECLARATIONS}\n{body}");
        let (verdict, diagnostics) = entry_outcome(entry, &body);
        session.record(
            id,
            entry,
            "unsanctioned_store_sink",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), 17);
    session.verify_or_emit(include_str!("locks/unsanctioned_store_sink.verdicts.lock"));
}
