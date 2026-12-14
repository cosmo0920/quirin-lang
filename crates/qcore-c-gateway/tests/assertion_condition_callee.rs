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

//! Card FQ-15 (`P0-UNIT-TEST-ASSERTION-PATH-LEAKS`): controls for the one
//! declaration the card adds to `qcore-provider-librdkafka`,
//! `ut_ack_get_type` (`librdkafka/topic_partition_constructors.qv`), the
//! condition callee of librdkafka's acknowledge unit tests' `RD_UT_ASSERT`s;
//! report `docs/reports/fq-15-p0-unit-test-assertion-path-leaks/README.md`.
//!
//! The fixture is the measured shape of `ut_case_acknowledge_accept`
//! (`rdunittest_acknowledge.c:253-290`): an owned test object, an
//! `RD_UT_ASSERT` whose condition calls `ut_ack_get_type`, then the release.
//! The macro expands on one line, as librdkafka's does. Without the
//! declaration the condition is refused (rule 63 (2) names the uncontracted
//! callee) and the leak on the failing assertion's `return 1` rests on a test
//! the analyzer did not read. With it the condition is a declared, borrowing
//! call whose scalar result is compared, so the failing arm is a path of the
//! function under the analyzer's path reading (P1) and the leak is published
//! beside no refusal. The body read in the declaration's comment is why that
//! arm is feasible: `ut_ack_get_type` returns `-99`, no enumerator, when the
//! lookup misses. The negative controls release on the failing arm too: no
//! leak with the declaration (`Safe`), only the refusal without it.
//!
//! Windows (LLP64): the 64-bit offset is `long long`; the enumeration has a
//! negative enumerator, so Clang gives it `int` on both targets (rule 12u),
//! as the contract's `i32` reads.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

/// The production module that declares `ut_ack_get_type`.
const CONSTRUCTORS: &str = include_str!(
    "../../../providers/qcore-provider-librdkafka/contracts/librdkafka/topic_partition_constructors.qv"
);

/// A synthetic owned test object (test assumptions, not a library model).
const OBJECT: &str = "module contract;
extern fn m_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};
extern fn m_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

/// The declarations, the acknowledgement enumeration and the assertion macro
/// (`rdunittest.h:93-106` without its logging and abort arm).
const PRELUDE: &str = "\
struct m { int x; };
struct m *m_new(void);
void m_free(struct m *p);
typedef enum ack_type_s { ACK_ACQUIRED = -1, ACK_GAP = 0, ACK_ACCEPT = 1 } ack_type;
ack_type ut_ack_get_type(void *rkshare, const char *topic, int partition, long long offset);
#define RD_UT_ASSERT(expr) do { if (!(expr)) { return 1; } } while (0)
";

const CALLEE: &str = "ut_ack_get_type";
const REFUSAL: &str = "call to uncontracted function `ut_ack_get_type` in branch condition";

fn contracts(declared: bool) -> ResourceContracts {
    let mut sources = BTreeMap::from([("object.qcore".to_owned(), OBJECT.to_owned())]);
    if declared {
        sources.insert(
            "librdkafka/topic_partition_constructors.qv".to_owned(),
            CONSTRUCTORS.to_owned(),
        );
    }
    load_resource_contract_sources(&sources).expect("the fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn leaks(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
            .count()
    }

    fn refused(&self) -> bool {
        self.diagnostics.iter().any(|kind| match kind {
            LegacyDiagnosticKind::Unsupported { description } => description == REFUSAL,
            _ => false,
        })
    }

    fn names_the_callee(&self) -> bool {
        self.diagnostics.iter().any(|kind| match kind {
            LegacyDiagnosticKind::Unsupported { description } => description.contains(CALLEE),
            _ => false,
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

/// `body` is `int t(void *rkshare, const char *topic)`'s body.
fn analyze(body: &str, declared: bool) -> Run {
    let source = format!("{PRELUDE}int t(void *rkshare, const char *topic) {{\n{body}\n}}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "t",
        &contracts(declared),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = &summary_of(&outcome).functions["t"];
    let run = Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    };
    // The case's own contract set is part of the source the lock digests.
    let mut keys = run.diagnostics.iter().map(key).collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(
        &format!("// declared: {declared}\n{source}"),
        match run.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            _ => "Unknown",
        },
        keys,
    );
    run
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

/// `ut_case_acknowledge_accept`'s shape: the failing assertion returns before
/// the release.
const LEAKING: &str = "\
struct m *msg = m_new();
RD_UT_ASSERT(ut_ack_get_type(rkshare, topic, 0, 5) == ACK_ACQUIRED);
m_free(msg);
return 0;";

/// The same assertion after the release: no path keeps the object.
const RELEASED_FIRST: &str = "\
struct m *msg = m_new();
m_free(msg);
RD_UT_ASSERT(ut_ack_get_type(rkshare, topic, 0, 5) == ACK_ACQUIRED);
return 0;";

/// Positive: with the declaration the condition is read, and the failing
/// assertion's leak is published beside no refusal: its arm is a path of the
/// function, not one behind a refused test.
#[test]
fn the_declared_condition_publishes_the_failing_assertion_leak() {
    if !clang_available() {
        return;
    }
    let run = analyze(LEAKING, true);
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
    assert_eq!(run.leaks(), 1, "{run:?}");
    assert!(!run.names_the_callee(), "{run:?}");
    assert!(
        run.diagnostics
            .iter()
            .all(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "the leak is the only leaf: {run:?}"
    );
}

/// The base reading: without the declaration the condition is refused and
/// the leak rests on that refused test (the measured rows before the card).
#[test]
fn the_undeclared_condition_is_refused() {
    if !clang_available() {
        return;
    }
    let run = analyze(LEAKING, false);
    assert!(run.refused(), "{run:?}");
    assert_eq!(run.leaks(), 1, "{run:?}");
    assert_eq!(run.status, AnalysisStatus::Unsafe, "{run:?}");
}

/// Negative: released before the assertion, the declared condition owes
/// nothing on either arm, so the function is `Safe` and rechecks; without
/// the declaration it keeps only the refusal (`Unknown`), never a leak.
#[test]
fn a_release_before_the_assertion_owes_nothing() {
    if !clang_available() {
        return;
    }
    let declared = analyze(RELEASED_FIRST, true);
    assert_eq!(declared.status, AnalysisStatus::Safe, "{declared:?}");
    assert_eq!(declared.leaks(), 0, "{declared:?}");
    let undeclared = analyze(RELEASED_FIRST, false);
    assert_eq!(undeclared.status, AnalysisStatus::Unknown, "{undeclared:?}");
    assert_eq!(undeclared.leaks(), 0, "{undeclared:?}");
    assert!(undeclared.refused(), "{undeclared:?}");
}

/// The declaration is the module's own text: every parameter borrowed, the
/// result a scalar, and the plugin premise its partition release names.
#[test]
fn the_declaration_borrows_every_parameter() {
    let declaration = CONSTRUCTORS
        .split("extern fn ut_ack_get_type(")
        .nth(1)
        .and_then(|rest| rest.split("};").next())
        .expect("the module declares ut_ack_get_type");
    for parameter in ["rkshare", "topic", "partition", "offset"] {
        assert!(
            declaration.contains(&format!("resource_borrowed({parameter});")),
            "{parameter}"
        );
    }
    assert!(declaration.contains("resource_return_none();"));
    assert!(declaration.contains("resource_premise(rk_plugin_callback_closure,"));
    assert!(!declaration.contains("resource_released"));
    assert!(!declaration.contains("resource_retained_by"));
}

/// Every case above, replayed through `analyze` and pinned by
/// `locks/assertion_condition_callee.verdicts.lock` (verdict, diagnostic
/// keys, source and contract digests). The source digest covers whether the
/// case loads the production module; the contract digest covers both
/// modules. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("object.qcore", OBJECT),
        ("librdkafka/topic_partition_constructors.qv", CONSTRUCTORS),
    ]);
    let session = verdict_lock::replay_suite(
        "assertion_condition_callee",
        "t",
        "object+librdkafka/topic_partition_constructors",
        &contracts_sha,
        &[
            (
                "the_declared_condition_publishes_the_failing_assertion_leak",
                the_declared_condition_publishes_the_failing_assertion_leak as fn(),
            ),
            (
                "the_undeclared_condition_is_refused",
                the_undeclared_condition_is_refused as fn(),
            ),
            (
                "a_release_before_the_assertion_owes_nothing",
                a_release_before_the_assertion_owes_nothing as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/assertion_condition_callee.verdicts.lock"
    ));
}
