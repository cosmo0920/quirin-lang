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

//! Card W44-CONDITION-CALL-INDIRECT-ARGUMENT — controlling expressions whose
//! contracted call takes indirect `Borrowed` arguments (`p->x`, `&s->buf`,
//! `p->arr[i]`, `a->name`) lower their argument-read obligations onto the
//! evaluated condition edge before the `ContractCall`, respecting short-circuit
//! `&&`/`||` edges and keeping uncontracted callees, custody-taking positions,
//! and released/unchecked-NULL bases strictly refused or accused.
//!
//! All fixtures are LLP64-safe: no `long`/`unsigned long` at contract
//! positions, no hosted headers, and no pinned line numbers.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyCfg, LegacyDiagnosticKind, LegacyInstruction,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(void);
void *q_alloc_nullable(void);
void q_free(void *);
int f_int(int x);
int strcmp(const char *a, const char *b);
int check_buf(const void *buf);
int c_consume(void *p);
int c_release(void *p);
int c_out(void **out);
int uncontracted(int x);
";

const CONTRACTS_SOURCE: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_alloc_nullable() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn f_int(x: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(x);
    ensures normal resource_return_none();
};

extern fn strcmp(a: ptr<const, u8>, b: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
};

extern fn check_buf(buf: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(buf);
    ensures normal resource_return_none();
};

extern fn c_consume(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nonnull);
    ensures normal resource_return_none();
};

extern fn c_release(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn c_out(out: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_out(out, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "condition_call_indirect_arg.qcore".to_owned(),
        CONTRACTS_SOURCE.to_owned(),
    )]))
    .unwrap()
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W44 condition-call indirect-arg test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
    cfg: LegacyCfg,
}

impl Run {
    fn has_unsupported(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Unsupported { .. }))
    }

    fn calls(&self, callee: &str) -> usize {
        self.cfg
            .nodes
            .iter()
            .filter(|node| {
                matches!(
                    &node.instruction,
                    LegacyInstruction::ContractCall { function, .. } if function == callee
                )
            })
            .count()
    }

    fn has_indirect_read_for(&self, base: &str) -> bool {
        self.cfg.nodes.iter().any(|node| {
            matches!(
                &node.instruction,
                LegacyInstruction::IndirectScalarAccess { bases, chains, .. }
                    if bases.iter().any(|b| b == base)
                        || chains.iter().any(|c| c.root == base)
            )
        })
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("these fixtures project partially")
        }
    }
}

fn analyze(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome);
    let result = &summary.functions["subject"];
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
        cfg: result.cfg.clone(),
    }
}

#[test]
fn if_condition_call_with_scalar_member_read_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct item { int x; };
        int subject(void) {
            struct item *p = q_alloc();
            int hit = 0;
            if (f_int(p->x) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn short_circuit_and_null_guard_before_indirect_arg_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct item { int x; };
        int subject(void) {
            struct item *p = q_alloc_nullable();
            int hit = 0;
            if (p && f_int(p->x) == 0) {
                hit = 1;
            }
            if (p) {
                q_free(p);
            }
            return hit;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn short_circuit_or_null_guard_before_indirect_arg_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct item { int x; };
        int subject(void) {
            struct item *p = q_alloc_nullable();
            int hit = 0;
            if (!p || f_int(p->x) == 0) {
                hit = 1;
            }
            if (p) {
                q_free(p);
            }
            return hit;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn if_condition_strcmp_with_two_pointer_member_reads_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct named { const char *name; };
        int subject(struct named *a, struct named *b) {
            int same = 0;
            if (strcmp(a->name, b->name) == 0) {
                same = 1;
            }
            return same;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("strcmp"), 1);
}

#[test]
fn while_condition_call_with_member_address_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct state { int buf; };
        void subject(void) {
            struct state *s = q_alloc();
            while (check_buf(&s->buf) > 0) {
            }
            q_free(s);
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("check_buf"), 1);
}

#[test]
fn if_condition_call_with_member_array_subscript_certifies() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct vec { int arr[4]; };
        int subject(int i) {
            struct vec *p = q_alloc();
            int hit = 0;
            if (f_int(p->arr[i]) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(run.status, AnalysisStatus::Safe, "{:?}", run.diagnostics);
    assert_eq!(run.calls("f_int"), 1);
    assert!(run.has_indirect_read_for("p"));
}

#[test]
fn negative_uncontracted_callee_in_condition_stays_refused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct item { int x; };
        int subject(void) {
            struct item *p = q_alloc();
            int hit = 0;
            if (uncontracted(p->x) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "uncontracted callee must stay refused: {:?}",
        run.diagnostics
    );
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

#[test]
fn negative_released_base_in_condition_call_arg_is_never_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct item { int x; };
        int subject(void) {
            struct item *p = q_alloc();
            q_free(p);
            if (f_int(p->x) == 0) {
                return 1;
            }
            return 0;
        }",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "released base dereference in condition call must never certify Safe: {:?}",
        run.diagnostics
    );
}

#[test]
fn negative_unchecked_null_base_in_condition_call_arg_is_never_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct item { int x; };
        int subject(void) {
            struct item *p = q_alloc_nullable();
            int hit = 0;
            if (f_int(p->x) == 0) {
                hit = 1;
            }
            if (p) {
                q_free(p);
            }
            return hit;
        }",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "unchecked-NULL base in condition call must never certify Safe: {:?}",
        run.diagnostics
    );
}

#[test]
fn negative_inverted_short_circuit_guard_is_never_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct item { int x; };
        int subject(void) {
            struct item *p = q_alloc_nullable();
            int hit = 0;
            if (!p && f_int(p->x) == 0) {
                hit = 1;
            }
            if (p) {
                q_free(p);
            }
            return hit;
        }",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "inverted short-circuit guard (!p && f(p->x)) must never certify Safe: {:?}",
        run.diagnostics
    );
}

#[test]
fn negative_custody_owned_param_with_indirect_arg_stays_refused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct holder { void *ptr; };
        int subject(void) {
            struct holder *p = q_alloc();
            int hit = 0;
            if (c_consume(p->ptr) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "Owned/consumed parameter with indirect arg in condition must stay refused: {:?}",
        run.diagnostics
    );
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

#[test]
fn negative_custody_released_nonnull_param_with_indirect_arg_stays_refused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct holder { void *ptr; };
        int subject(void) {
            struct holder *p = q_alloc();
            int hit = 0;
            if (c_release(p->ptr) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "Released(nonnull) parameter with indirect arg in condition must stay refused: {:?}",
        run.diagnostics
    );
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

#[test]
fn negative_custody_out_param_with_indirect_arg_stays_refused() {
    if !clang_available() {
        return;
    }
    let run = analyze(
        "struct holder { void *ptr; };
        int subject(void) {
            struct holder *p = q_alloc();
            int hit = 0;
            if (c_out(&p->ptr) == 0) {
                hit = 1;
            }
            q_free(p);
            return hit;
        }",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "Out parameter with indirect arg in condition must stay refused: {:?}",
        run.diagnostics
    );
    assert!(run.has_unsupported(), "{:?}", run.diagnostics);
}

/// Every case above, replayed and pinned by
/// `locks/condition_call_indirect_arg.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "condition_call_indirect_arg",
        "subject",
        "condition_call_indirect_arg",
        &verdict_lock::canonical_contracts_sha256(&[(
            "condition_call_indirect_arg.qcore",
            CONTRACTS_SOURCE,
        )]),
        &[
            (
                "if_condition_call_with_scalar_member_read_certifies",
                if_condition_call_with_scalar_member_read_certifies as fn(),
            ),
            (
                "short_circuit_and_null_guard_before_indirect_arg_certifies",
                short_circuit_and_null_guard_before_indirect_arg_certifies as fn(),
            ),
            (
                "short_circuit_or_null_guard_before_indirect_arg_certifies",
                short_circuit_or_null_guard_before_indirect_arg_certifies as fn(),
            ),
            (
                "if_condition_strcmp_with_two_pointer_member_reads_certifies",
                if_condition_strcmp_with_two_pointer_member_reads_certifies as fn(),
            ),
            (
                "while_condition_call_with_member_address_certifies",
                while_condition_call_with_member_address_certifies as fn(),
            ),
            (
                "if_condition_call_with_member_array_subscript_certifies",
                if_condition_call_with_member_array_subscript_certifies as fn(),
            ),
            (
                "negative_uncontracted_callee_in_condition_stays_refused",
                negative_uncontracted_callee_in_condition_stays_refused as fn(),
            ),
            (
                "negative_released_base_in_condition_call_arg_is_never_safe",
                negative_released_base_in_condition_call_arg_is_never_safe as fn(),
            ),
            (
                "negative_unchecked_null_base_in_condition_call_arg_is_never_safe",
                negative_unchecked_null_base_in_condition_call_arg_is_never_safe as fn(),
            ),
            (
                "negative_inverted_short_circuit_guard_is_never_safe",
                negative_inverted_short_circuit_guard_is_never_safe as fn(),
            ),
            (
                "negative_custody_owned_param_with_indirect_arg_stays_refused",
                negative_custody_owned_param_with_indirect_arg_stays_refused as fn(),
            ),
            (
                "negative_custody_released_nonnull_param_with_indirect_arg_stays_refused",
                negative_custody_released_nonnull_param_with_indirect_arg_stays_refused as fn(),
            ),
            (
                "negative_custody_out_param_with_indirect_arg_stays_refused",
                negative_custody_out_param_with_indirect_arg_stays_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/condition_call_indirect_arg.verdicts.lock"
    ));
}
