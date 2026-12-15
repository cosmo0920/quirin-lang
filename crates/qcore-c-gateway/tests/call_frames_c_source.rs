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

//! Card **FQ-46** (follow-up `CALL-FRAMES-NO-SOURCE-FIXTURE`, gateway rule
//! 10b's call frame): C-source fixtures, run through the public
//! [`analyze_unrestricted_c11`] route, that tie the construction of the call
//! frame's allow-list to the arm it feeds.
//!
//! Rule 10b keeps a joined-provenance relation `site -> p` across a contracted
//! call only when `p` is in `cfg.conditional_names`, which `legacy_c.rs`
//! builds as `unique_local_names ∩ frame_protected_locals − formals`. Before
//! this suite only direct `Facts::step` tests drove the call arm, so nothing
//! went red when that construction was widened.
//!
//! Every fixture has the same shape: `p` starts as an unknown pointer, a
//! nullable acquisition replaces it on the null arm, a contracted call
//! (`f_observe`, one borrowed parameter, no result) intervenes, and `f_free(p)`
//! releases whichever object `p` then names. The joined relation is what
//! settles the acquisition's site `Released` at the exit; the lookup's identity
//! refusal (`UnknownAlias`) stays, so every verdict is `Unknown` (rule 10b:
//! the rule settles a disposition, it never resolves an identity).
//!
//! * `plain_01_survives_the_call`: `p` is an automatic local whose address
//!   is never taken, so it is in the frame and the site settles *through* the
//!   call.
//! * `twin_01_address_escapes_to_file_scope`: the same body, except that
//!   `&p` is first stored into a file-scope object, so the intervening call,
//!   though handed nothing of `p`'s, may store any pointer into `p` through
//!   `*saved`, and the released object need not be the acquired one. `p` is
//!   outside the frame and the site stays `Mixed`. (Card FQ-42's
//!   `ADDRESS_TAKEN` control covers the address handed to the call through a
//!   local copy; handing `&p` to the call directly is refused by the importer,
//!   so no call would be crossed.)
//!
//! Widening the construction to admit an address-taken local turns the twin
//! red (it settles `Released`, an unsound settlement); restoring the pre-rule
//! blanket forget at a call turns the plain fixture red. Card FQ-46's report
//! records both mutations and their logs. These are synthetic `f_*` contracts:
//! trusted test assumptions, not facts about any library.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, LegacyInstruction,
    LegacyProgramSummary, ResourceContracts, SiteDisposition, UnrestrictedLegacyResult,
    analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const CONTRACTS: &str = "module contract;

extern fn f_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn f_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn f_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

// No integer type appears at a contract position, so the text reads the same
// under LP64 and LLP64 (docs/development/windows-types.md).
const DECLARATIONS: &str = "\
void *f_new(void);\n\
void f_observe(void *p);\n\
void f_free(void *p);\n\
extern void *external;\n\
extern void *other;\n\
extern void **saved;\n";

const CASES: &[(&str, &str)] = &[
    (
        "plain_01_survives_the_call",
        "int w(void) {\n\
         void *p = external;\n\
         if (!p) {\n\
         p = f_new();\n\
         if (!p) return -1;\n\
         }\n\
         f_observe(other);\n\
         f_free(p);\n\
         return 0;\n\
         }",
    ),
    (
        "twin_01_address_escapes_to_file_scope",
        "int w(void) {\n\
         void *p = external;\n\
         saved = &p;\n\
         if (!p) {\n\
         p = f_new();\n\
         if (!p) return -1;\n\
         }\n\
         f_observe(other);\n\
         f_free(p);\n\
         return 0;\n\
         }",
    ),
];

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_frames_c_source.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent call-frame fixture test: {reason}");
            false
        }
    }
}

fn case(id: &str) -> &'static str {
    CASES
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, body)| *body)
        .expect("a named case")
}

fn verdict_of(result: &UnrestrictedLegacyResult) -> &'static str {
    match result {
        UnrestrictedLegacyResult::Safe(_) => "Safe",
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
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

/// The published verdict and `w`'s summary.
fn analyse(body: &str) -> (&'static str, LegacyFunctionSummary) {
    let source = format!("{DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let function = program(&result)
        .functions
        .get("w")
        .expect("w analysed")
        .clone();
    (verdict_of(&result), function)
}

/// `w`'s sorted, de-duplicated diagnostic kinds. No line is pinned.
fn diagnostic_keys(function: &LegacyFunctionSummary) -> Vec<String> {
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| format!("{:?}", diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    keys
}

/// The acquisition site's disposition at the exit that releases it: the one
/// exit carrying a site (the early `return -1` carries none).
fn released_exit_disposition(function: &LegacyFunctionSummary) -> SiteDisposition {
    let sites = function
        .exits
        .iter()
        .flat_map(|exit| &exit.sites)
        .collect::<Vec<_>>();
    assert_eq!(sites.len(), 1, "one acquisition site: {:?}", function.exits);
    sites[0].disposition
}

/// The call the relation has to cross was imported as a contracted call, so a
/// fixture cannot pass because the importer refused the call instead.
fn crosses_a_contracted_call(function: &LegacyFunctionSummary) -> bool {
    function.cfg.nodes.iter().any(|node| {
        matches!(
            &node.instruction,
            LegacyInstruction::ContractCall { function, .. } if function == "f_observe"
        )
    })
}

#[test]
fn a_plain_local_survives_a_contracted_call() {
    if !clang_available() {
        return;
    }
    let (verdict, function) = analyse(case("plain_01_survives_the_call"));
    assert!(crosses_a_contracted_call(&function));
    assert!(
        function.cfg.conditional_names.contains("p"),
        "the frame list built from source must carry `p`: {:?}",
        function.cfg.conditional_names
    );
    assert_eq!(
        released_exit_disposition(&function),
        SiteDisposition::Released,
        "the relation must survive the call and settle the site: {:?}",
        function.exits
    );
    // The lookup's identity refusal stays (rule 10b).
    assert_eq!(verdict, "Unknown");
    assert_eq!(function.status, AnalysisStatus::Unknown);
    assert!(
        diagnostic_keys(&function)
            .iter()
            .any(|key| key == "UnknownAlias { variable: \"p\" }"),
        "{:?}",
        function.diagnostics
    );
}

#[test]
fn an_address_taken_twin_is_poisoned_by_the_call() {
    if !clang_available() {
        return;
    }
    let id = "twin_01_address_escapes_to_file_scope";
    let (verdict, function) = analyse(case(id));
    assert!(crosses_a_contracted_call(&function), "{id}");
    // The verdict-bearing decision first, so a widened frame list is
    // reported as the unsound settlement it is.
    assert_ne!(
        released_exit_disposition(&function),
        SiteDisposition::Released,
        "{id}: UNSOUND SETTLEMENT across a call that may write `p`: {:?}",
        function.exits
    );
    assert_eq!(
        released_exit_disposition(&function),
        SiteDisposition::Mixed,
        "{id}"
    );
    assert!(
        !function.cfg.conditional_names.contains("p"),
        "{id}: an address-taken `p` entered the frame list: {:?}",
        function.cfg.conditional_names
    );
    assert_eq!(verdict, "Unknown", "{id}");
    assert_eq!(function.status, AnalysisStatus::Unknown, "{id}");
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("call_frames_c_source.qv", CONTRACTS)]);
    let mut session = verdict_lock::VerdictLockSession::new("call_frames_c_source");
    for &(id, body) in CASES {
        let full_source = format!("{DECLARATIONS}{body}\n");
        let (verdict, function) = analyse(body);
        session.record(
            id,
            "w",
            "call_frames_c_source",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostic_keys(&function),
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!("locks/call_frames_c_source.verdicts.lock"));
}
