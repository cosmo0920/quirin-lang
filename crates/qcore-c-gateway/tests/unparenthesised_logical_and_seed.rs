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

//! Card **CG10-UNPARENTHESISED-LOGICAL-AND-SEED**:
//! `borrowed_actual::seed_addresses_and_writes` does not treat logical AND
//! (`x && p`) or bitwise AND (`x & p`) as taking the address of `p`, while
//! strictly preserving seeding for every real unary `&p` (including `x && &p`,
//! `f(&p)`, `(&p)`, `(void *)&p`, `a = &p`, `c ? &p : &q`, `&(p)`, and
//! address-taken aliases).
//!
//! All fixture declarations are Windows-types-safe (no plain `long`, no
//! platform-width-dependent types at contract positions).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const INDIRECT: &str = "indirect memory access is outside the resource projection";

const DECLARATIONS: &str = "\
typedef struct list_s { void **elems; int cnt; } list_t;
int el_count(list_t *head);
typedef struct conf_s conf_t;
struct conf_s { int flags; list_t assignors; };
typedef struct kafka_s kafka_t;
struct kafka_s { int type; conf_t rk_conf; };
void keep_ptr(kafka_t **p);
void keep_void(void *p);
";

fn contracts() -> ResourceContracts {
    let file = |name: &str, text: &str| (name.to_owned(), text.to_owned());
    load_resource_contract_sources(&BTreeMap::from([
        file("q_base.qv", include_str!("fixtures/contracts/q_base.qv")),
        file(
            "embedded_list.qv",
            include_str!("fixtures/contracts/embedded_list.qv"),
        ),
    ]))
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
            eprintln!(
                "skipping Clang-dependent CG10-UNPARENTHESISED-LOGICAL-AND-SEED test: {reason}"
            );
            false
        }
    }
}

fn run(source: &str) -> (AnalysisStatus, Vec<String>) {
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
    let descriptions = result
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => description.clone(),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    verdict_lock::record_running_case(&text, &format!("{:?}", result.status), descriptions.clone());
    (result.status, descriptions)
}

fn assert_safe(source: &str) {
    let (status, descriptions) = run(source);
    assert_eq!(status, AnalysisStatus::Safe, "{source}\n{descriptions:?}");
}

/// Not `Safe`: the gate refuses the access, or W44-CHAIN-CALL took the actual
/// and refuses its unresolved root `rk`.
fn assert_keeps_the_gate(source: &str) {
    let (status, descriptions) = run(source);
    assert_ne!(status, AnalysisStatus::Safe, "{source}\n{descriptions:?}");
    assert!(
        descriptions
            .iter()
            .any(|d| d == INDIRECT || d == "UnknownAlias { variable: \"rk\" }"),
        "{source}\n{descriptions:?}"
    );
}

#[test]
fn unparenthesised_logical_and_does_not_seed_rhs() {
    if !clang_available() {
        return;
    }
    // `x && rk` (unparenthesised, nothing after `rk`): logical AND, NOT `&rk`.
    assert_safe(
        "int subject(kafka_t *rk, int x) { if (x && rk) return 1; \
         return el_count(&rk->rk_conf.assignors); }",
    );
    // Bitwise AND on an integer local beside a borrowed address actual.
    assert_safe(
        "int subject(kafka_t *rk, int flags, int mask) { if (flags & mask) return 1; \
         return el_count(&rk->rk_conf.assignors); }",
    );
}

#[test]
fn real_unary_address_expressions_still_keep_the_gate() {
    if !clang_available() {
        return;
    }
    // `x && &rk != 0`: the address is compared and dropped, so nothing can
    // write `rk` through it, and W44-CHAIN-CALL reads the later actual.
    assert_safe(
        "int subject(kafka_t *rk, int x) { if (x && &rk != 0) return 1; \
         return el_count(&rk->rk_conf.assignors); }",
    );
    // `f(&rk)`: unary address-of in call argument MUST be seeded.
    assert_keeps_the_gate(
        "int subject(kafka_t *rk) { keep_ptr(&rk); \
         return el_count(&rk->rk_conf.assignors); }",
    );
    // `(void *)&rk`: cast before unary address-of MUST be seeded (fail-closed).
    assert_keeps_the_gate(
        "int subject(kafka_t *rk) { keep_void((void *)&rk); \
         return el_count(&rk->rk_conf.assignors); }",
    );
    // `(&rk)` and `&(rk)`: parenthesised unary address-of MUST be seeded.
    assert_keeps_the_gate(
        "int subject(kafka_t *rk) { keep_ptr((&rk)); \
         return el_count(&rk->rk_conf.assignors); }",
    );
    assert_keeps_the_gate(
        "int subject(kafka_t *rk) { keep_ptr(&(rk)); \
         return el_count(&rk->rk_conf.assignors); }",
    );
    // `a = &rk` (address-taken alias): MUST be caught fail-closed.
    assert_keeps_the_gate(
        "int subject(kafka_t *rk) { kafka_t **alias = &rk; *alias = 0; \
         return el_count(&rk->rk_conf.assignors); }",
    );
    // `c ? &rk : &other`: ternary unary address-of MUST be seeded.
    assert_keeps_the_gate(
        "int subject(kafka_t *rk, kafka_t *other, int c) { \
         keep_ptr(c ? &rk : &other); \
         return el_count(&rk->rk_conf.assignors); }",
    );
    // Beside the same test, an address that does escape, a release and a null
    // or released rebinding stay refused.
    for escape in [
        "keep_ptr(&rk);",
        "kafka_t **alias = &rk; *alias = 0;",
        "kafka_t **alias; alias = &rk; *alias = 0;",
        "q_free(rk);",
        "rk = 0;",
        "rk = q_alloc(); q_free(rk);",
    ] {
        let source = format!(
            "void *q_alloc(void); void q_free(void *p); \
             int subject(kafka_t *rk, int x) {{ if (x && &rk != 0) return 1; \
             {escape} return el_count(&rk->rk_conf.assignors); }}"
        );
        let (status, descriptions) = run(&source);
        assert_ne!(status, AnalysisStatus::Safe, "{source}\n{descriptions:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/unparenthesised_logical_and_seed.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("q_base.qv", include_str!("fixtures/contracts/q_base.qv")),
        (
            "embedded_list.qv",
            include_str!("fixtures/contracts/embedded_list.qv"),
        ),
    ]);
    let session = verdict_lock::replay_suite(
        "unparenthesised_logical_and_seed",
        "subject",
        "q_base+embedded_list",
        &contracts_sha,
        &[
            (
                "unparenthesised_logical_and_does_not_seed_rhs",
                unparenthesised_logical_and_does_not_seed_rhs as fn(),
            ),
            (
                "real_unary_address_expressions_still_keep_the_gate",
                real_unary_address_expressions_still_keep_the_gate as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/unparenthesised_logical_and_seed.verdicts.lock"
    ));
}
