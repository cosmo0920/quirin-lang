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

//! Card **FQ-05** (`RETURN-CALL-ACTUAL-NULL-UNTRACKED-ROOT`, gateway rule
//! 74va): a C02-P borrowed call actual (`borrowed_actual.rs`) that dereferences
//! a never-bound root (`ROOT -> FIELD` or `ROOT -> F1 -> F2`) carries family
//! S's base obligation in `ContractCall`, in statement, return, assignment and
//! condition positions.
//!
//! At the base `56f0bf31b`, `k_read(p->n, 0, 0); return 0;` and
//! `return k_read(p->n, 0, 0);` through a null untracked `p` were both `Safe`
//! because `borrowed_actual_spans` exempted the actual from the lexical gate
//! without attaching a base obligation for `p`.
//!
//! The fixtures use the generic `k_*` surface of
//! `fixtures/contracts/descriptor_generic.qv`; `Safe` here is `Safe` over
//! those synthetic trusted test assumptions.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

// `__SIZE_TYPE__` and `__PTRDIFF_TYPE__` keep `usize`/`isize` contract
// positions readable on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); \
void k_free(void *p); \
__PTRDIFF_TYPE__ k_read(int fd, void *b, __SIZE_TYPE__ n); \
struct s { int n; void *buf; struct s *next; struct s *q; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "descriptor_generic.qv".to_owned(),
        include_str!("fixtures/contracts/descriptor_generic.qv").to_owned(),
    )]))
    .expect("the fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent borrowed-actual null test: {reason}");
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
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// The status of `w`, its sorted de-duplicated diagnostic keys, and its
/// rule-14n null-premise variable names.
fn outcome(body: &str) -> (&'static str, Vec<String>, Vec<String>) {
    let source = format!("{DECLARATIONS} {body}");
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
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    let mut premises = function
        .null_premises
        .iter()
        .map(|premise| premise.variable.clone())
        .collect::<Vec<_>>();
    premises.sort();
    premises.dedup();
    (status, keys, premises)
}

struct Rows(Vec<String>);

impl Rows {
    fn new() -> Self {
        Self(Vec::new())
    }

    fn expect(&mut self, label: &str, body: &str, status: &str, vector: &[&str]) {
        let (measured, keys, _) = outcome(body);
        let keys = keys.iter().map(String::as_str).collect::<Vec<_>>();
        if (measured, keys.clone()) != (status, vector.to_vec()) {
            self.0.push(format!(
                "{label}: {body}\n  measured {measured} {keys:?}, expected {status} {vector:?}"
            ));
        }
    }

    fn expect_premises(
        &mut self,
        label: &str,
        body: &str,
        status: &str,
        vector: &[&str],
        expected_premises: &[&str],
    ) {
        let (measured, keys, premises) = outcome(body);
        let keys = keys.iter().map(String::as_str).collect::<Vec<_>>();
        let premises = premises.iter().map(String::as_str).collect::<Vec<_>>();
        if (measured, keys.clone(), premises.clone())
            != (status, vector.to_vec(), expected_premises.to_vec())
        {
            self.0.push(format!(
                "{label}: {body}\n  measured {measured} {keys:?} premises={premises:?}, expected {status} {vector:?} premises={expected_premises:?}"
            ));
        }
    }

    fn check(self) {
        assert!(
            self.0.is_empty(),
            "{} rows differ:\n{}",
            self.0.len(),
            self.0.join("\n")
        );
    }
}

/// Positive controls: a borrowed call actual read through a null untracked
/// root is refused (`Unknown`, `unknown_alias:p`) in statement, return,
/// B01 call-in-scalar, assignment and condition positions, for scalar and
/// pointer members, chains, and null-joined roots.
#[test]
fn borrowed_call_actual_through_null_untracked_root_is_refused() {
    if !clang_available() {
        return;
    }
    let mut rows = Rows::new();
    for (label, body) in [
        (
            "statement position, const root",
            "long w(void) { const struct s *p = 0; k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "return whole call, const root",
            "long w(void) { const struct s *p = 0; return k_read(p->n, 0, 0); }",
        ),
        (
            "return B01 call-in-scalar",
            "long w(void) { const struct s *p = 0; return 1 + k_read(p->n, 0, 0); }",
        ),
        (
            "statement position, mutable root",
            "long w(void) { struct s *p = 0; k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "null spelled as cast",
            "long w(void) { const struct s *p = (void *)0; return k_read(p->n, 0, 0); }",
        ),
        (
            "pointer member at borrowed position",
            "long w(void) { const struct s *p = 0; return k_read(0, p->buf, 0); }",
        ),
        (
            "multi-hop chain through null root",
            "long w(void) { const struct s *p = 0; return k_read(p->q->n, 0, 0); }",
        ),
        (
            "null-joined root (rule 83)",
            "long w(const struct s *f) { const struct s *p = 0; if (f) p = f; return k_read(p->n, 0, 0); }",
        ),
        (
            "condition position",
            "long w(void) { const struct s *p = 0; if (k_read(p->n, 0, 0) < 0) return -1; return 0; }",
        ),
        (
            "assignment position",
            "long w(void) { const struct s *p = 0; long r = k_read(p->n, 0, 0); return r; }",
        ),
        (
            "second borrowed actual null, first formal",
            "long w(const struct s *f) { const struct s *p = 0; return k_read(f->n, p->buf, 0); }",
        ),
    ] {
        rows.expect(label, body, "Unknown", &["unknown_alias:p"]);
    }
    rows.check();
}

/// Negative controls: bindings that discharge family S's base obligation keep
/// `Safe` in both statement and return positions; a member-of-formal root
/// rests on rule 14n's named premise; a record-value `.` read dereferences
/// nothing and needs no premise.
#[test]
fn discharged_roots_and_value_reads_keep_safe() {
    if !clang_available() {
        return;
    }
    let mut rows = Rows::new();
    for (label, body) in [
        (
            "unbound formal, return",
            "long w(const struct s *p) { return k_read(p->n, 0, 0); }",
        ),
        (
            "unbound formal, statement",
            "long w(const struct s *p) { k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "uninitialised local, return",
            "long w(void) { const struct s *p; return k_read(p->n, 0, 0); }",
        ),
        (
            "copy of formal, return",
            "long w(const struct s *f) { const struct s *p = f; return k_read(p->n, 0, 0); }",
        ),
        (
            "null-guarded local, return",
            "long w(void) { const struct s *p = 0; if (!p) return 0; return k_read(p->n, 0, 0); }",
        ),
        (
            "null-guarded local, statement",
            "long w(void) { const struct s *p = 0; if (!p) return 0; k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "record value member, return",
            "long w(void) { struct s v; return k_read(v.n, 0, 0); }",
        ),
        (
            "record value member, statement",
            "long w(void) { struct s v; k_read(v.n, 0, 0); return 0; }",
        ),
        (
            "pointer member of formal",
            "long w(const struct s *p) { return k_read(0, p->buf, 0); }",
        ),
        (
            "multi-hop chain of formal",
            "long w(const struct s *p) { return k_read(p->q->n, 0, 0); }",
        ),
    ] {
        rows.expect_premises(label, body, "Safe", &[], &[]);
    }
    // A pointer read from a formal's member is target-free, unknown, possibly
    // null: family S's base obligation discharges it under rule 14n's named
    // premise on `p`, never silently.
    rows.expect_premises(
        "member of formal, return",
        "long w(const struct s *f) { const struct s *p = f->next; return k_read(p->n, 0, 0); }",
        "Safe",
        &[],
        &["p"],
    );
    rows.expect_premises(
        "member of formal, statement",
        "long w(const struct s *f) { const struct s *p = f->next; k_read(p->n, 0, 0); return 0; }",
        "Safe",
        &[],
        &["p"],
    );
    rows.check();
}

/// Reporting a null borrowed-actual root does not suppress custody diagnostics
/// (such as a leak on another argument) on the same call.
#[test]
fn base_refusal_does_not_suppress_call_custody_diagnostics() {
    if !clang_available() {
        return;
    }
    let (status, keys, _) = outcome(
        "long w(void) { const struct s *p = 0; void *h = k_alloc(8); k_read(p->n, h, 0); return 0; }",
    );
    assert_eq!(status, "Unsafe");
    assert_eq!(keys, vec!["leak", "unknown_alias:p"]);
}

/// On the derived-return CFG (rule 119) a summarised formal is seeded as a
/// possibly-null derived base. Rule 74va reads its borrowed-actual bases
/// through the same view family S reads them through, so the formal's actual
/// `ic->in` keeps `Safe` (the `get_input_chunk_source_name` shape), while a
/// null local root on the same CFG is still refused.
#[test]
fn derived_return_cfg_reads_bases_through_family_s_view() {
    if !clang_available() {
        return;
    }
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "derived_result_generic.qv".to_owned(),
        include_str!("fixtures/contracts/derived_result_generic.qv").to_owned(),
    )]))
    .expect("the derived-result fixture loads");
    let prelude = "char *d_alloc(__SIZE_TYPE__ n); void d_free(void *p);\n\
        struct in_ins { char *alias; char name[64]; };\n\
        struct ic { int fs_backlog; struct in_ins *in; };\n\
        const char *in_name(struct in_ins *ins) {\n\
            if (ins->alias) { return ins->alias; }\n\
            return ins->name;\n\
        }\n";
    let status = |helper: &str| {
        let source = format!(
            "{prelude}{helper}\nvoid w(struct ic *ic) {{ const char *s = source_name(ic); (void)s; }}"
        );
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "w",
            &contracts,
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
        program(&result)
            .functions
            .get("source_name")
            .expect("source_name analysed")
            .status
    };
    assert_eq!(
        status("static const char *source_name(struct ic *ic) { return in_name(ic->in); }"),
        AnalysisStatus::Safe
    );
    assert_ne!(
        status(
            "static const char *source_name(struct ic *ic) { const struct ic *p = 0; \
             if (ic->fs_backlog) { return in_name(p->in); } return in_name(ic->in); }"
        ),
        AnalysisStatus::Safe
    );
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "descriptor_generic.qv",
        include_str!("fixtures/contracts/descriptor_generic.qv"),
    )]);
    let mut session = verdict_lock::VerdictLockSession::new("borrowed_actual_null_untracked_root");
    let cases: &[(&str, &str)] = &[
        (
            "null_01_statement_const_root",
            "long w(void) { const struct s *p = 0; k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "null_02_return_whole_call_const_root",
            "long w(void) { const struct s *p = 0; return k_read(p->n, 0, 0); }",
        ),
        (
            "null_03_return_b01_call_in_scalar",
            "long w(void) { const struct s *p = 0; return 1 + k_read(p->n, 0, 0); }",
        ),
        (
            "null_04_statement_mutable_root",
            "long w(void) { struct s *p = 0; k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "null_05_cast_null",
            "long w(void) { const struct s *p = (void *)0; return k_read(p->n, 0, 0); }",
        ),
        (
            "null_06_pointer_member_borrowed",
            "long w(void) { const struct s *p = 0; return k_read(0, p->buf, 0); }",
        ),
        (
            "null_07_multi_hop_chain",
            "long w(void) { const struct s *p = 0; return k_read(p->q->n, 0, 0); }",
        ),
        (
            "null_08_null_joined_root_rule83",
            "long w(const struct s *f) { const struct s *p = 0; if (f) p = f; return k_read(p->n, 0, 0); }",
        ),
        (
            "null_09_condition_position",
            "long w(void) { const struct s *p = 0; if (k_read(p->n, 0, 0) < 0) return -1; return 0; }",
        ),
        (
            "null_10_assignment_position",
            "long w(void) { const struct s *p = 0; long r = k_read(p->n, 0, 0); return r; }",
        ),
        (
            "null_11_second_actual_null_first_formal",
            "long w(const struct s *f) { const struct s *p = 0; return k_read(f->n, p->buf, 0); }",
        ),
        (
            "safe_01_unbound_formal_return",
            "long w(const struct s *p) { return k_read(p->n, 0, 0); }",
        ),
        (
            "safe_02_unbound_formal_statement",
            "long w(const struct s *p) { k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "safe_03_uninit_local_return",
            "long w(void) { const struct s *p; return k_read(p->n, 0, 0); }",
        ),
        (
            "safe_04_copy_of_formal_return",
            "long w(const struct s *f) { const struct s *p = f; return k_read(p->n, 0, 0); }",
        ),
        (
            "safe_05_null_guarded_local_return",
            "long w(void) { const struct s *p = 0; if (!p) return 0; return k_read(p->n, 0, 0); }",
        ),
        (
            "safe_06_null_guarded_local_statement",
            "long w(void) { const struct s *p = 0; if (!p) return 0; k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "safe_07_record_value_member_return",
            "long w(void) { struct s v; return k_read(v.n, 0, 0); }",
        ),
        (
            "safe_08_record_value_member_statement",
            "long w(void) { struct s v; k_read(v.n, 0, 0); return 0; }",
        ),
        (
            "safe_09_pointer_member_of_formal",
            "long w(const struct s *p) { return k_read(0, p->buf, 0); }",
        ),
        (
            "safe_10_multi_hop_chain_of_formal",
            "long w(const struct s *p) { return k_read(p->q->n, 0, 0); }",
        ),
        (
            "safe_11_member_of_formal_return_premise",
            "long w(const struct s *f) { const struct s *p = f->next; return k_read(p->n, 0, 0); }",
        ),
        (
            "safe_12_member_of_formal_statement_premise",
            "long w(const struct s *f) { const struct s *p = f->next; k_read(p->n, 0, 0); return 0; }",
        ),
        (
            "unsafe_01_base_refusal_keeps_leak",
            "long w(void) { const struct s *p = 0; void *h = k_alloc(8); k_read(p->n, h, 0); return 0; }",
        ),
    ];
    for &(id, body) in cases {
        let full_source = format!("{DECLARATIONS} {body}");
        let (verdict, diagnostics, _) = outcome(body);
        session.record(
            id,
            "w",
            "descriptor_generic",
            &contracts_sha,
            &full_source,
            verdict,
            diagnostics,
        );
    }
    assert_eq!(session.len(), 24);
    session.verify_or_emit(include_str!(
        "locks/borrowed_actual_null_untracked_root.verdicts.lock"
    ));
}

/// Card **GROUPED-READ-INFERS-NONNULL-FORMAL**: a grouped borrowed call actual
/// (`k_read((p)->n, 0, 0)`) over a null-joined local must be refused as
/// `Unknown` (`unknown_alias:p`), not promoted to `Safe` under an inferred
/// non-null formal `f`.
#[test]
fn grouped_read_of_null_joined_borrowed_actual_is_refused() {
    if !clang_available() {
        return;
    }
    let mut rows = Rows::new();
    for (label, body) in [
        (
            "grouped statement borrowed actual over null-joined local",
            "long w(const struct s *f) { const struct s *p = 0; if (f) p = f; k_read((p)->n, 0, 0); return 0; }",
        ),
        (
            "double-grouped statement borrowed actual over null-joined local",
            "long w(const struct s *f) { const struct s *p = 0; if (f) p = f; k_read(((p))->n, 0, 0); return 0; }",
        ),
        (
            "grouped return borrowed actual over null-joined local",
            "long w(const struct s *f) { const struct s *p = 0; if (f) p = f; return k_read((p)->n, 0, 0); }",
        ),
    ] {
        rows.expect(label, body, "Unknown", &["unknown_alias:p"]);
    }
    rows.expect(
        "null-free copy with grouped borrowed actual stays Safe",
        "long w(const struct s *f) { const struct s *p = f; return k_read((p)->n, 0, 0); }",
        "Safe",
        &[],
    );
    rows.check();

    // Parity negative control: releasing `f` gives the exact same outcome for
    // plain and grouped borrowed actuals.
    let plain_release = "long w(struct s *f) { const struct s *p = 0; if (f) p = f; long r = k_read(p->n, 0, 0); k_free(f); return r; }";
    let grouped_release = "long w(struct s *f) { const struct s *p = 0; if (f) p = f; long r = k_read((p)->n, 0, 0); k_free(f); return r; }";
    assert_eq!(outcome(plain_release), outcome(grouped_release));
}
