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

//! Card **MAY-ALIAS-REPEATED-TYPEDEF-UNREAD** (gateway rule 5f): repeated
//! forward typedefs (`typedef struct s S; typedef struct s S; struct s { … };`)
//! and distinct opaque struct/union typedefs (`typedef struct a A; typedef
//! struct b B;`) keep their tag in `AggregateFacts::pointed_record` instead of
//! collapsing to `Unread`, while disagreeing or untyped spellings stay
//! fail-closed.
//!
//! `Safe` here is `Safe` over synthetic trusted declarations and promotes
//! nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn k_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn k_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

const CALLEES: &str = "void k_free(void *p); void k_look(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "repeated_typedef_alias.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent repeated-typedef-alias test: {reason}");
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

fn outcome(unit: &str) -> (&'static str, Vec<String>) {
    let source = format!("{CALLEES}\n{unit}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

fn expect_all(units: &[&str], accepted: impl Fn(&str, &[String]) -> bool) {
    if !clang_available() {
        return;
    }
    let wrong = units
        .iter()
        .filter_map(|unit| {
            let (status, keys) = outcome(unit);
            (!accepted(status, &keys)).then(|| format!("{unit}: {status} {keys:?}"))
        })
        .collect::<Vec<_>>();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Repeated forward typedefs resolve to their record: unrelated file-scope and
/// loaded reads stay `Safe`, while reads of the same record stay `Unknown`.
#[test]
fn repeated_forward_typedef_distinguishes_unrelated_records() {
    expect_all(
        &[
            // Unrelated file-scope record read after releasing repeated typedef `S *`.
            "typedef struct s S; typedef struct s S; struct s { int n; }; \
             struct t { int m; }; struct t *g; \
             int w(S *q) { k_free(q); return g->m; }",
            // Unrelated loaded record read after releasing repeated typedef `S *`.
            "typedef struct s S; typedef struct s S; struct s { int n; }; \
             struct t { int m; }; struct h { struct t *p; }; \
             int w(struct h *h, S *q) { k_free(q); return h->p->m; }",
            // Repeated forward union typedef vs distinct struct.
            "typedef union u U; typedef union u U; union u { int n; }; \
             struct t { int m; }; struct t *g; \
             int w(U *q) { k_free(q); return g->m; }",
        ],
        |status, keys| status == "Safe" && keys.is_empty(),
    );

    expect_all(
        &[
            // Same record read through file-scope `struct s *` after releasing repeated `S *`.
            "typedef struct s S; typedef struct s S; struct s { int n; }; \
             struct s *g; \
             int w(S *q) { k_free(q); return g->n; }",
            // Same record read through file-scope `S *` after releasing repeated `S *`.
            "typedef struct s S; typedef struct s S; struct s { int n; }; \
             S *g; \
             int w(S *q) { k_free(q); return g->n; }",
            // Same record read through loaded `S *` after releasing `struct s *`.
            "typedef struct s S; typedef struct s S; struct s { int n; }; \
             struct h { S *p; }; \
             int w(struct h *h, struct s *q) { k_free(q); return h->p->n; }",
        ],
        |status, keys| {
            status == "Unknown" && keys.iter().any(|key| key.starts_with("unknown_alias:"))
        },
    );
}

/// Distinct opaque struct/union typedefs do not collapse to `Unread`: they are
/// unrelated to other records and to each other, while equal tags still relate.
#[test]
fn opaque_typedefs_distinguish_different_tags_and_relate_equal_tags() {
    expect_all(
        &[
            // Releasing opaque `A *` does not relate to defined `struct t *g`.
            "typedef struct a A; struct t { int m; }; struct t *g; \
             int w(A *q) { k_free(q); return g->m; }",
            // Repeated opaque `A *` does not relate to defined `struct t *g`.
            "typedef struct a A; typedef struct a A; struct t { int m; }; struct t *g; \
             int w(A *q) { k_free(q); return g->m; }",
            // Distinct opaque `A *` and `B *`: view of `void *` as defined `S *` is unrelated to `A *` and `B *`.
            "typedef struct a A; typedef struct b B; struct s { int n; }; \
             int w(void *v, A *a, B *b) { int k; k = ((struct s *) v)->n; \
             k_look(a); k_look(b); return k; }",
            // Distinct opaque union typedef vs defined struct.
            "typedef union ua UA; struct t { int m; }; struct t *g; \
             int w(UA *q) { k_free(q); return g->m; }",
            // Distinct opaque struct typedefs `A *` and `B *` are unrelated.
            "typedef struct a A; typedef struct b B; \
             int w(A *p, B *q) { k_free(q); k_look(p); return 0; }",
        ],
        |status, keys| status == "Safe" && keys.is_empty(),
    );

    expect_all(
        &[
            // Equal opaque tag via `A *` and `A2 *` stays related.
            "typedef struct a A; typedef struct a A2; \
             int w(A *p, A2 *q) { k_free(q); k_look(p); return 0; }",
            // Equal opaque tag via `struct a *` and `A *` stays related.
            "typedef struct a A; \
             int w(struct a *p, A *q) { k_free(q); k_look(p); return 0; }",
        ],
        |status, keys| {
            status == "Unknown" && keys.iter().any(|key| key.starts_with("unknown_alias:"))
        },
    );
}

/// Disagreeing repeated typedefs (shadowing in another scope) and multiply
/// defined tags stay `Unread` (fail-closed).
#[test]
fn disagreeing_repeated_typedefs_stay_fail_closed() {
    expect_all(
        &[
            // `S` names `struct a` at file scope and `struct b` in another block.
            "typedef struct a S; struct t { int m; }; struct t *g; \
             void other(void) { typedef struct b S; S *x = 0; (void)x; } \
             int w(S *q) { k_free(q); return g->m; }",
            // `Dup` names a tag defined twice in different scopes.
            "typedef struct dup Dup; struct t { int m; }; struct t *g; \
             void d1(void) { struct dup { int a; }; (void)sizeof(struct dup); } \
             void d2(void) { struct dup { int b; }; (void)sizeof(struct dup); } \
             int w(Dup *q) { k_free(q); return g->m; }",
        ],
        |status, keys| {
            status == "Unknown" && keys.iter().any(|key| key.starts_with("unknown_alias:"))
        },
    );
}

/// Every case above, replayed and pinned by `locks/repeated_typedef_alias.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "repeated_typedef_alias",
        "w",
        "repeated_typedef_alias",
        &verdict_lock::canonical_contracts_sha256(&[("repeated_typedef_alias.qv", CONTRACTS)]),
        &[
            (
                "repeated_forward_typedef_distinguishes_unrelated_records",
                repeated_forward_typedef_distinguishes_unrelated_records as fn(),
            ),
            (
                "opaque_typedefs_distinguish_different_tags_and_relate_equal_tags",
                opaque_typedefs_distinguish_different_tags_and_relate_equal_tags as fn(),
            ),
            (
                "disagreeing_repeated_typedefs_stay_fail_closed",
                disagreeing_repeated_typedefs_stay_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/repeated_typedef_alias.verdicts.lock"));
}
