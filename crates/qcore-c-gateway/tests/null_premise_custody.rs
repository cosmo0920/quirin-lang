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

//! Card NULL-SAFETY-PROPERTY (gateway rule 14n, USER DECISION 2026-10-10,
//! decision 1): a scalar access through a target-free, possibly-null
//! borrowed alias (a pointer-valued path read, rule 14b's interior alias) is
//! read non-null under a named premise the summary lists; every other
//! binding keeps its refusal.
//!
//! The fixture contracts are the CG00 harness's `q_*` assumptions: trusted
//! test assumptions, not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *p);
struct S { int a; char *name; struct S *next; long counts[4]; };
struct iovec { void *iov_base; unsigned long iov_len; };
struct source { struct iovec *iov; int iovlen; unsigned curvec; unsigned curoff; };
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "q_base.qv".to_owned(),
        include_str!("fixtures/contracts/q_base.qv").to_owned(),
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
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    descriptions: Vec<String>,
    premises: Vec<(usize, String)>,
}

fn run(source: &str) -> Run {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        descriptions: result
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
        premises: result
            .null_premises
            .iter()
            .map(|premise| (premise.line, premise.variable.clone()))
            .collect(),
    }
}

/// `Safe`, resting on exactly the named premises on these variables.
fn assert_safe_on(source: &str, variables: &[&str]) {
    let outcome = run(source);
    assert_eq!(
        outcome.status,
        AnalysisStatus::Safe,
        "{source}\n{outcome:?}"
    );
    assert!(outcome.descriptions.is_empty(), "{source}\n{outcome:?}");
    let mut named = outcome
        .premises
        .iter()
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>();
    named.dedup();
    assert_eq!(named, variables, "{source}\n{outcome:?}");
}

#[test]
fn an_interior_alias_dereference_rests_on_a_named_premise() {
    if !clang_available() {
        return;
    }
    // Rule 14b's alias (CG10-INTERIOR-ALIAS-NULLABILITY's shape); before
    // this card, `UnknownAlias { variable: "n" }`.
    assert_safe_on(
        "int subject(struct S *a) { struct S *n = &a->next[a->a]; return n->a; }",
        &["n"],
    );
    assert_safe_on(
        "int subject(struct S *a) { struct S *n = &a->next[a->a]; int v = n->a; return v; }",
        &["n"],
    );
    // snappy.c's `peek`, reduced: one premise per line and variable (both
    // dereferences of `iv` are on one line).
    let source = "unsigned long subject(struct source *s, unsigned long *len) {
           if (s->curvec < (unsigned) s->iovlen) {
             struct iovec *iv = &s->iov[s->curvec];
             if (s->curoff < iv->iov_len) { *len = iv->iov_len - s->curoff; return 1; }
           }
           *len = 0; return 0; }";
    assert_safe_on(source, &["iv"]);
    let outcome = run(source);
    assert_eq!(outcome.premises.len(), 1, "{outcome:?}");
}

#[test]
fn no_premise_where_nothing_is_read_through_the_alias() {
    if !clang_available() {
        return;
    }
    let outcome =
        run("int subject(struct S *a) { struct S *n = &a->next[a->a]; n = 0; return a->a; }");
    assert_eq!(outcome.status, AnalysisStatus::Safe, "{outcome:?}");
    assert!(outcome.premises.is_empty(), "{outcome:?}");
    // A plain pointer read of a never-bound root leaves its destination
    // unbound: custody already reads its dereference as an untracked object
    // (W43-INDIRECT-ACCESS-GENERAL). Card RETURN-STRICT-MEMBER-NULL-UNTRACKED-
    // ROOT (rule 74v): the bare `return n->a;` used to lower through B01's
    // obligation-free `OpaqueValue`, so no premise was named, while
    // `return n->a + 1;` and `int v = n->a; return v;` name `n`. It now
    // carries family S's base and names the same premise.
    for source in [
        "int subject(struct S *a) { struct S *n = a->next; return n->a; }",
        "int subject(struct S *a) { struct S *n = a->next; return n->a + 1; }",
        "int subject(struct S *a) { struct S *n = a->next; int v = n->a; return v; }",
    ] {
        let outcome = run(source);
        assert_eq!(outcome.status, AnalysisStatus::Safe, "{outcome:?}");
        assert_eq!(
            outcome.premises,
            vec![(5, "n".to_owned())],
            "{source}\n{outcome:?}"
        );
    }
}

#[test]
fn every_other_obligation_is_decided_as_before() {
    if !clang_available() {
        return;
    }
    // A null literal is no unknown alias: no premise (custody's reading of
    // it is unchanged).
    let outcome = run("int subject(void) { struct S *p = 0; int v = p->a; return v; }");
    assert!(outcome.premises.is_empty(), "{outcome:?}");
    // A tracked allocation stays the custody rule's question.
    let outcome =
        run("int subject(void) { struct S *p = q_alloc(); int v = p->a; q_free(p); return v; }");
    assert!(outcome.premises.is_empty(), "{outcome:?}");
    // Deliberate pin update, LEXICAL-ROUTES-PREEMPT-TYPED-FALLBACKS:
    // W42's original store still refuses its unsettled base. An independent
    // scalar-only Clang plan now discharges the access under the named null
    // premise; the pointer itself stays nullable and custody positions below
    // still refuse it. Syntax admission alone would not justify this result.
    assert_safe_on(
        "int subject(struct S *a) { struct S *n = &a->next[a->a]; n->a = 1; return 0; }",
        &["n"],
    );
    // Deliberate pin update for the same card's W44 chain alternative:
    // Clang independently establishes this unique, non-address-taken root's
    // bound-untracked eligibility, and every per-hop obligation discharges.
    // The root remains nullable under the same explicitly named premise.
    assert_safe_on(
        "int subject(struct S *a) { struct S *n = &a->next[a->a]; int v = n->a + n->next->a; return v; }",
        &["n"],
    );
    // The alias stays possibly null for custody: releasing it discharges
    // nothing and is refused as before.
    let outcome = run("void subject(struct S *a) { struct S *n = &a->next[1]; q_free(n); }");
    assert_ne!(outcome.status, AnalysisStatus::Safe, "{outcome:?}");
    assert!(outcome.premises.is_empty(), "{outcome:?}");
}

// -- Card R135-4 (rule 120a): target-free Derived(Borrowed) null-deref premise -

const DERIVED_CONTRACTS: &str = "\
module contract;\n\
extern fn q_alloc() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn q_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable); ensures normal resource_return_none(); };\n\
extern fn r_meta_read(ch: ptr<mut, u8>, meta_buf: ptr<mut, ptr<mut, u8>>, meta_len: ptr<mut, u8>) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(ch);\n\
    ensures normal resource_borrowed(meta_buf);\n\
    ensures normal resource_borrowed(meta_len);\n\
    ensures normal resource_out_derived(meta_buf, ch, nullable);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn r_borrowed(ch: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(ch);\n\
    ensures normal resource_return_borrowed_from(ch, nullable);\n\
};\n\
extern fn r_exact(ch: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(ch);\n\
    ensures normal resource_return_alias(ch, nullable);\n\
};\n\
extern fn r_interior(ch: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(ch);\n\
    ensures normal resource_return_interior(ch, nullable);\n\
};\n\
";

const DERIVED_DECLS: &str = "\
void *q_alloc(void); void q_free(void *p);\n\
int r_meta_read(void *ch, char **meta_buf, int *meta_len);\n\
char *r_borrowed(void *ch);\n\
char *r_exact(void *ch);\n\
char *r_interior(void *ch);\n\
struct chunk_wrap { void *chunk; };\n\
";

fn run_derived(source: &str) -> Run {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "r135_4_derived.qv".to_owned(),
        DERIVED_CONTRACTS.to_owned(),
    )]))
    .expect("derived contracts load");
    let text = format!("{DERIVED_DECLS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        descriptions: result
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
        premises: result
            .null_premises
            .iter()
            .map(|premise| (premise.line, premise.variable.clone()))
            .collect(),
    }
}

#[test]
fn target_free_derived_borrowed_deref_rests_on_a_named_premise() {
    if !clang_available() {
        return;
    }
    // Positive: reduced from `flb_input_chunk_get_event_type` (`cio_meta_read`
    // writes a target-free `Derived(Borrowed, nullable)` out-slot into `buf`).
    let outcome = run_derived(
        "int subject(struct chunk_wrap *ic) {\n\
             int len = 0;\n\
             int ret;\n\
             char *buf = 0;\n\
             ret = r_meta_read(ic->chunk, &buf, &len);\n\
             if (ret == -1) return -1;\n\
             if (buf[2] == 1) return 1;\n\
             return 0;\n\
         }",
    );
    assert_eq!(outcome.status, AnalysisStatus::Safe, "{outcome:?}");
    assert!(outcome.descriptions.is_empty(), "{outcome:?}");
    assert_eq!(
        outcome
            .premises
            .iter()
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>(),
        vec!["buf"],
        "{outcome:?}"
    );

    // Positive: direct `resource_return_borrowed_from(..., nullable)` scalar read.
    let outcome = run_derived(
        "int subject(void *ch) {\n\
             char *buf = r_borrowed(ch);\n\
             return buf[0];\n\
         }",
    );
    assert_eq!(outcome.status, AnalysisStatus::Safe, "{outcome:?}");
    assert!(outcome.descriptions.is_empty(), "{outcome:?}");
    assert_eq!(
        outcome
            .premises
            .iter()
            .map(|(_, v)| v.as_str())
            .collect::<Vec<_>>(),
        vec!["buf"],
        "{outcome:?}"
    );
}

#[test]
fn derived_borrowed_premise_refuses_tracked_non_borrowed_mixed_null_join_and_free() {
    if !clang_available() {
        return;
    }
    // Negative: tracked `Derived(Borrowed)` (non-empty targets) is never premised.
    let tracked = run_derived(
        "int subject(void) {\n\
             void *owner = q_alloc();\n\
             int len = 0;\n\
             char *buf = 0;\n\
             r_meta_read(owner, &buf, &len);\n\
             int v = buf[0];\n\
             q_free(owner);\n\
             return v;\n\
         }",
    );
    assert_eq!(tracked.status, AnalysisStatus::Unknown, "{tracked:?}");
    assert!(tracked.premises.is_empty(), "{tracked:?}");

    // Negative: `Derived(Exact, nullable)` is never premised.
    let exact = run_derived(
        "int subject(void *ch) {\n\
             char *buf = r_exact(ch);\n\
             return buf[0];\n\
         }",
    );
    assert_eq!(exact.status, AnalysisStatus::Unknown, "{exact:?}");
    assert!(exact.premises.is_empty(), "{exact:?}");

    // Negative: `Derived(Interior, nullable)` is never premised.
    let interior = run_derived(
        "int subject(void *ch) {\n\
             char *buf = r_interior(ch);\n\
             return buf[0];\n\
         }",
    );
    assert_eq!(interior.status, AnalysisStatus::Unknown, "{interior:?}");
    assert!(interior.premises.is_empty(), "{interior:?}");

    // Negative: `Derivation::Mixed` (Borrowed joined with Interior) is never premised.
    let mixed = run_derived(
        "int subject(void *ch, int c) {\n\
             char *buf;\n\
             if (c) buf = r_borrowed(ch); else buf = r_interior(ch);\n\
             return buf[0];\n\
         }",
    );
    assert_eq!(mixed.status, AnalysisStatus::Unknown, "{mixed:?}");
    assert!(mixed.premises.is_empty(), "{mixed:?}");

    // Negative: rule 83 literal-NULL join into `buf` refuses the premise.
    let null_join = run_derived(
        "int subject(void *ch, int c) {\n\
             int len = 0;\n\
             char *buf = 0;\n\
             if (c) r_meta_read(ch, &buf, &len);\n\
             return buf[0];\n\
         }",
    );
    assert_eq!(null_join.status, AnalysisStatus::Unknown, "{null_join:?}");
    assert!(null_join.premises.is_empty(), "{null_join:?}");

    // Negative: `q_free(buf)` on a `Derived(Borrowed)` binding stays refused.
    let release = run_derived(
        "void subject(void *ch) {\n\
             int len = 0;\n\
             char *buf = 0;\n\
             r_meta_read(ch, &buf, &len);\n\
             q_free(buf);\n\
         }",
    );
    assert_ne!(release.status, AnalysisStatus::Safe, "{release:?}");
    assert!(release.premises.is_empty(), "{release:?}");
}
