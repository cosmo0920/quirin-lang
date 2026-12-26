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

//! Card **ADDRINFO-RESOURCE-KIND**: `getaddrinfo` and `freeaddrinfo` as
//! `quirin-provider-libc` declares them (`libc/socket.qv`, kind `addrinfo`),
//! beside its heap allocator (`libc/memory.qv`).
//!
//! `resource_kinds.rs` checks the kind over a synthetic surface; this suite
//! loads the production modules byte for byte. It checks the pair in both
//! directions, the leak, the second release and the failure return, and that
//! no caller of the shapes Fluent Bit uses becomes a false accusation: a list
//! that is either libc's or the caller's own heap list, chosen by a flag
//! (`flb_net_tcp_connect`), and static wrappers that return, release or store
//! a libc list. A `Safe` here is `Safe` over the libc assumptions.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    ResourceKind, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const SOCKET: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/socket.qv");
const MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");

/// A second resolver whose list is plain heap memory with its own release, as
/// Fluent Bit's `flb_net_getaddrinfo` / `flb_net_free_translated_addrinfo`.
const TRANSLATED: &str = "module contract;
extern fn k_translated_lookup(node: ptr<const, u8>, res: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(node);
    ensures normal resource_borrowed(res);
    ensures normal resource_on_return(eq, 0, resource_written(res));
    ensures normal resource_return_none();
};
extern fn k_translated_free(input: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(input, nullable);
    ensures normal resource_return_none();
};
";

const DECLARATIONS: &str = "\
struct addrinfo { int ai_flags; struct addrinfo *ai_next; };
int getaddrinfo(const char *node, const char *service, const struct addrinfo *hints, struct addrinfo **res);
void freeaddrinfo(struct addrinfo *res);
void *malloc(__SIZE_TYPE__ size);
void free(void *ptr);
int k_translated_lookup(const char *node, struct addrinfo **res);
void k_translated_free(struct addrinfo *input);
";

const MODULES: [(&str, &str); 3] = [
    ("libc/memory.qv", MEMORY),
    ("libc/socket.qv", SOCKET),
    ("test/translated_list.qv", TRANSLATED),
];

/// One case: its lock id, the body defining `w`, the program verdict and the
/// kind-mismatched releases (`acquired<-released`) it must report.
type Case = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

/// The pair, both mismatches, the leak, the second release, the failure edge.
const CONTROLS: &[Case] = &[
    (
        "pair",
        "void w(void) { struct addrinfo *r = 0; if (getaddrinfo(\"h\", 0, 0, &r) != 0) return; freeaddrinfo(r); }",
        "Safe",
        &[],
    ),
    (
        "pair_status_in_a_local",
        "void w(void) { struct addrinfo *r; int e = getaddrinfo(\"h\", 0, 0, &r); if (e) return; freeaddrinfo(r); }",
        "Safe",
        &[],
    ),
    (
        "free_of_a_list",
        "void w(void) { struct addrinfo *r = 0; if (getaddrinfo(\"h\", 0, 0, &r) != 0) return; free(r); }",
        "Unsafe",
        &["addrinfo<-heap"],
    ),
    (
        "freeaddrinfo_of_heap",
        "void w(void) { struct addrinfo *p = malloc(sizeof(struct addrinfo)); if (!p) return; freeaddrinfo(p); }",
        "Unsafe",
        &["heap<-addrinfo"],
    ),
    (
        "leaked_list",
        "void w(void) { struct addrinfo *r = 0; if (getaddrinfo(\"h\", 0, 0, &r) != 0) return; }",
        "Unsafe",
        &[],
    ),
    (
        "second_release",
        "void w(void) { struct addrinfo *r = 0; if (getaddrinfo(\"h\", 0, 0, &r) != 0) return; freeaddrinfo(r); freeaddrinfo(r); }",
        "Unsafe",
        &[],
    ),
    (
        "failure_owns_nothing",
        "void w(void) { struct addrinfo *r = 0; if (getaddrinfo(\"h\", 0, 0, &r) == 0) freeaddrinfo(r); }",
        "Safe",
        &[],
    ),
    (
        "release_on_the_failure_edge",
        "void w(void) { struct addrinfo *r = 0; if (getaddrinfo(\"h\", 0, 0, &r) != 0) { freeaddrinfo(r); return; } freeaddrinfo(r); }",
        "Unknown",
        &[],
    ),
    (
        "untested_status",
        "void w(void) { struct addrinfo *r = 0; getaddrinfo(\"h\", 0, 0, &r); freeaddrinfo(r); }",
        "Unknown",
        &[],
    ),
];

/// Correct callers whose list the analysis cannot attribute to one kind:
/// refused, never accused.
const NEVER_ACCUSED: &[Case] = &[
    (
        "two_resolvers_joined_status",
        "int w(int a) { int e; struct addrinfo *r; if (a) { e = k_translated_lookup(\"h\", &r); } else { e = getaddrinfo(\"h\", 0, 0, &r); } if (e) return -1; if (a) { k_translated_free(r); } else { freeaddrinfo(r); } return 0; }",
        "Unknown",
        &[],
    ),
    (
        "two_resolvers_tested_per_arm",
        "int w(int a) { struct addrinfo *r = 0; if (a) { int e = k_translated_lookup(\"h\", &r); if (e) return -1; } else { int e = getaddrinfo(\"h\", 0, 0, &r); if (e) return -1; } if (a) { k_translated_free(r); } else { freeaddrinfo(r); } return 0; }",
        "Unknown",
        &[],
    ),
    (
        "heap_or_libc_list",
        "int w(int a) { struct addrinfo *r = 0; if (a) { r = malloc(sizeof(struct addrinfo)); if (!r) return -1; } else { if (getaddrinfo(\"h\", 0, 0, &r)) return -1; } if (a) { free(r); } else { freeaddrinfo(r); } return 0; }",
        "Unknown",
        &[],
    ),
    (
        "null_or_libc_list",
        "int w(int a) { struct addrinfo *r = 0; if (a) { if (getaddrinfo(\"h\", 0, 0, &r)) return -1; } if (a) { freeaddrinfo(r); } else { free(r); } return 0; }",
        "Unknown",
        &[],
    ),
    (
        "wrapper_returns_a_list",
        "static struct addrinfo *l(void) { struct addrinfo *r = 0; if (getaddrinfo(\"h\", 0, 0, &r) != 0) return 0; return r; } void w(void) { struct addrinfo *q = l(); if (!q) return; freeaddrinfo(q); }",
        "Unknown",
        &[],
    ),
    (
        "wrapper_releases_a_list",
        "static void d(struct addrinfo *p) { if (p) freeaddrinfo(p); } void w(void) { struct addrinfo *r = 0; if (getaddrinfo(\"h\", 0, 0, &r) != 0) return; d(r); }",
        "Unknown",
        &[],
    ),
    (
        "wrapper_stores_a_list",
        "static int l(struct addrinfo **o) { struct addrinfo *t = 0; if (getaddrinfo(\"h\", 0, 0, &t) != 0) return -1; *o = t; return 0; } void w(void) { struct addrinfo *r = 0; if (l(&r) != 0) return; freeaddrinfo(r); }",
        "Unknown",
        &[],
    ),
];

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &MODULES
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect::<BTreeMap<_, _>>(),
    )
    .expect("the libc modules load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent address-list test: {reason}");
            false
        }
    }
}

fn analyze(source: &str) -> (&'static str, LegacyProgramSummary) {
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    match analyze_unrestricted_c11(&unit, "w", &contracts()).expect("the unit analyses") {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate).expect("the certificate rechecks");
            ("Safe", certificate.summary.clone())
        }
        UnrestrictedLegacyResult::Unsafe(summary) => ("Unsafe", summary),
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => ("Unknown", summary),
        other => panic!("no per-function summary: {other:?}"),
    }
}

fn check(cases: &[Case]) {
    for (id, body, verdict, mismatches) in cases {
        let (measured, summary) = analyze(&format!("{DECLARATIONS}{body}"));
        let found = summary
            .functions
            .values()
            .flat_map(|function| &function.diagnostics)
            .filter_map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::KindMismatchedRelease {
                    acquired, released, ..
                } => Some(format!("{}<-{}", acquired.spelling(), released.spelling())),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(
            (measured, found.iter().map(String::as_str).collect()),
            (*verdict, mismatches.to_vec()),
            "{id}: {:#?}",
            summary.functions
        );
    }
}

/// Without the kind clauses the two mismatches are accepted: the defect this
/// card's kind closes, so the controls above test the kind and nothing else.
#[test]
fn without_the_kind_both_mismatched_releases_are_accepted() {
    if !clang_available() {
        return;
    }
    let heap = SOCKET.replace("    ensures normal resource_kind(res, addrinfo);\n", "");
    assert_ne!(heap, SOCKET);
    let contracts = load_resource_contract_sources(&BTreeMap::from([
        ("libc/memory.qv".to_owned(), MEMORY.to_owned()),
        ("libc/socket.qv".to_owned(), heap),
    ]))
    .expect("the heap-kind variant loads");
    for (id, body, _, _) in CONTROLS
        .iter()
        .filter(|(.., mismatches)| !mismatches.is_empty())
    {
        let source = format!("{DECLARATIONS}{body}");
        let unit = C11TranslationUnit {
            source: &source,
            ..Default::default()
        };
        let result = analyze_unrestricted_c11(&unit, "w", &contracts).expect("the unit analyses");
        assert!(
            matches!(result, UnrestrictedLegacyResult::Safe(_)),
            "{id}: {result:?}"
        );
    }
}

#[test]
fn the_production_pair_is_kinded() {
    let contracts = contracts();
    let release = contracts.contract("freeaddrinfo").expect("declared");
    assert_eq!(release.parameter_kind(0), ResourceKind::AddrInfo);
    let lookup = contracts
        .relational_contract("getaddrinfo")
        .expect("declared by return code");
    let kinds = lookup
        .classes
        .iter()
        .map(|class| class.contract.parameter_kind(3))
        .collect::<Vec<_>>();
    assert_eq!(kinds, [ResourceKind::AddrInfo, ResourceKind::Heap]);
}

#[test]
fn the_pair_is_released_only_by_its_own_finaliser() {
    if clang_available() {
        check(CONTROLS);
    }
}

#[test]
fn a_correct_caller_with_an_undecided_list_is_refused_not_accused() {
    if clang_available() {
        check(NEVER_ACCUSED);
    }
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let sha = verdict_lock::canonical_contracts_sha256(&MODULES);
    let mut session = verdict_lock::VerdictLockSession::new("addrinfo_custody");
    for (id, body, _, _) in CONTROLS.iter().chain(NEVER_ACCUSED) {
        let source = format!("{DECLARATIONS}{body}");
        let (verdict, summary) = analyze(&source);
        session.record(
            *id,
            "w",
            "libc/memory+socket+test/translated_list",
            &sha,
            &source,
            verdict,
            summary
                .functions
                .iter()
                .flat_map(|(name, function)| {
                    function
                        .diagnostics
                        .iter()
                        .map(move |diagnostic| format!("{name}: {:?}", diagnostic.kind))
                })
                .collect(),
        );
    }
    session.verify_or_emit(include_str!("locks/addrinfo_custody.verdicts.lock"));
}
