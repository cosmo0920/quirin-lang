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

//! Card **MAY-ALIAS-ELEMENT-INEQUALITY**: a pointer-inequality guard `p != q`
//! separates `p` from `q`, not `p + i` or `p + 1` from `q`.
//!
//! Only exact offset-0 accesses (`p->n`, `(*p).n`, `p[0].n`, `0[p].n`) may be
//! discharged by `p != q`. Non-zero or variable element accesses (`p[i].n`,
//! `p[1].n`, `i[p].n`, `1[p].n`, `(p + i)->n`, `(p + 1)->n`, `(*(p + i)).n`,
//! `(*(p + 1)).n`, `(p + i)[0].n`, `(&p[i])->n`, `(++p)->n`) keep the
//! may-alias obligation (`Unknown`, `unknown_alias:p/q`).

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
extern fn k_new() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nullable); };";

const CALLEES: &str = "void k_free(void *p); void *k_new(void);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "may_alias_element_inequality.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent may-alias-element-inequality test: {reason}");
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

fn expect_all(units: &[String], accepted: impl Fn(&str, &[String]) -> bool) {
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

fn aliased(status: &str, keys: &[String]) -> bool {
    status == "Unknown" && keys.iter().any(|key| key == "unknown_alias:p/q")
}

fn safe(status: &str, keys: &[String]) -> bool {
    status == "Safe" && keys.is_empty()
}

const SPELLINGS: &[(&str, &str)] = &[
    ("struct s { int n; }; struct r { int n; };", "struct s"),
    ("typedef struct s { int n; } S; struct r { int n; };", "S"),
];

fn spelled(rows: &[&str]) -> Vec<String> {
    SPELLINGS
        .iter()
        .flat_map(|(declarations, s)| {
            rows.iter()
                .map(move |row| format!("{declarations} {}", row.replace("%s", s)))
        })
        .collect()
}

/// Non-zero and variable element offsets are NOT discharged by `p != q`.
#[test]
fn nonzero_and_variable_offsets_are_not_discharged_by_inequality() {
    expect_all(
        &spelled(&[
            // Direct shapes from acceptance_matrix.json MAY-ALIAS-ELEMENT-INEQUALITY.
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) return p[i].n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return p[1].n; return 0; }",
            // Commutative subscript spellings.
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) return i[p].n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return 1[p].n; return 0; }",
            // Pointer arithmetic arrow and dereference spellings.
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) return (p + i)->n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (p + 1)->n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (1 + p)->n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (p - 1)->n; return 0; }",
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) return (*(p + i)).n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (*(p + 1)).n; return 0; }",
            // Zero subscript on an already-offset base.
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) return (p + i)[0].n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (p + 1)[0].n; return 0; }",
            // Address-of-element arrow and increment spellings.
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) return (&p[i])->n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (&p[1])->n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (++p)->n; return 0; }",
            // Stores and whole-record reads at non-zero / variable offset.
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) { p[i].n = 1; } return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) { p[1].n = 1; } return 0; }",
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) { (p + i)->n = 1; } return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) { (p + 1)->n = 1; } return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) { %s tmp = p[1]; return tmp.n; } return 0; }",
            "int w(%s *p, %s *q, int i) { k_free(q); if (p != q) { %s tmp = p[i]; return tmp.n; } return 0; }",
            // Negated equality (`if (p == q) return 0;`).
            "int w(%s *p, %s *q, int i) { k_free(q); if (p == q) return 0; return p[i].n; }",
            "int w(%s *p, %s *q) { k_free(q); if (p == q) return 0; return p[1].n; }",
            // Guard before release.
            "int w(%s *p, %s *q, int i) { if (p != q) { k_free(q); return p[i].n; } k_free(q); return 0; }",
            "int w(%s *p, %s *q) { if (p != q) { k_free(q); return p[1].n; } k_free(q); return 0; }",
            // LLP64-safe `__SIZE_TYPE__` index.
            "int w(%s *p, %s *q, __SIZE_TYPE__ i) { k_free(q); if (p != q) return p[i].n; return 0; }",
        ]),
        aliased,
    );
}

/// Exact offset-0 accesses (`p->n`, `(*p).n`, `p[0].n`, `0[p].n`) ARE
/// discharged by `p != q`, and provenance / unrelated-type controls stay Safe.
#[test]
fn exact_zero_offsets_and_controls_keep_their_discharge() {
    expect_all(
        &spelled(&[
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return p->n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (*p).n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return (p)->n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return p[0].n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return 0[p].n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return p[0U].n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) return p[(0)].n; return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) { p->n = 1; } return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) { (*p).n = 1; } return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p != q) { p[0].n = 1; } return 0; }",
            "int w(%s *p, %s *q) { k_free(q); if (p == q) { return 0; } else { return p[0].n; } }",
            "int w(%s *p, %s *q) {\n  k_free(q);\n  if (p == q) return 0;\n  return p[0].n;\n}",
            // Fresh body provenance discharges `p[i].n`.
            "int w(%s *q, int i) {\n  %s *p = k_new();\n  if (!p) {\n    k_free(q);\n    return 0;\n  }\n  k_free(q);\n  int k = p[i].n;\n  k_free(p);\n  return k;\n}",
            // Unrelated record type is not a peer.
            "int w(%s *p, struct r *q, int i) { k_free(q); return p[i].n; }",
        ]),
        safe,
    );
}

/// Every case above, replayed and pinned by `locks/may_alias_element_inequality.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "may_alias_element_inequality",
        "w",
        "may_alias_element_inequality",
        &verdict_lock::canonical_contracts_sha256(&[(
            "may_alias_element_inequality.qv",
            CONTRACTS,
        )]),
        &[
            (
                "nonzero_and_variable_offsets_are_not_discharged_by_inequality",
                nonzero_and_variable_offsets_are_not_discharged_by_inequality as fn(),
            ),
            (
                "exact_zero_offsets_and_controls_keep_their_discharge",
                exact_zero_offsets_and_controls_keep_their_discharge as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/may_alias_element_inequality.verdicts.lock"
    ));
}
