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

//! Card LEAK-WITNESS-CENSUS-REPLAY-DRIFT — the W44-LEAK-PIN-AUDIT census
//! (`legacy_leak_witness.rs`, behind `--features indirect-census`) shares
//! `Replay::step_census` with rule 84's replay and asserts agreement with the
//! settled work-list states before emitting witnesses.
//!
//! These fixtures exercise all hooks that previously drifted between the
//! custody work list and the census replay:
//! - nonzero scalar flags (`update_nonzero_scalar_flags`,
//!   `refine_nonzero_flag_edge`),
//! - interior refused operands (`refused_operands::apply_interior`),
//! - descriptor cell protocol edges (`descriptor_cells_route::refine_protocol`).
//!
//! Every fixture runs the real Clang-backed gateway over synthetic contracts.
//! `size_t` is spelled `__SIZE_TYPE__` so the text reads the same under LP64
//! and LLP64. `Safe` here is `Safe` over synthetic trusted test assumptions
//! and promotes nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const GENERIC_CONTRACTS: &str = include_str!("fixtures/contracts/resource_kinds_generic.qv");

const INTERIOR_CONTRACTS: &str = "\
module contract;\n\
extern fn sbuf_init(sbuf: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(sbuf);\n\
    ensures normal resource_interior_limited_init(sbuf, data);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn sbuf_write(data: ptr<mut, u8>, buf: ptr<const, u8>, len: usize) -> i32\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(data);\n\
    ensures normal resource_borrowed(buf);\n\
    ensures normal resource_borrowed(len);\n\
    ensures normal resource_interior_limited_owned(data, data);\n\
    ensures normal resource_return_none();\n\
};\n";

const PROTOCOL_CONTRACTS: &str = "\
module contract;\n\
extern fn ev_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
extern fn chan_protocols(c: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(c);\n\
    ensures normal resource_return_none();\n\
    quant cell #s: chan.ch[0] |-> #fresh(descriptor) when #s.ch[0] != -1;\n\
    quant cell #s: chan.ch[1] |-> #fresh(descriptor) when #s.ch[0] != -1;\n\
    quant cell #s: chan.event.fd |-> #same(ch[0]) when #s.ch[0] != -1;\n\
};\n";

// `size_t` through `__SIZE_TYPE__`: the same text under LP64 and LLP64.
const SCALAR_FLAG_SOURCE: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
void *k_alloc(size_t size);\n\
void k_free(void *p);\n\
void scalar_flag_leak(unsigned int n) {\n\
    int found = 0;\n\
    void *h = k_alloc(8);\n\
    for (; n > 0; n--) {\n\
        if (n == 2) {\n\
            found = 1;\n\
            break;\n\
        }\n\
    }\n\
    if (!found) return;\n\
}\n";

const SCALAR_FLAG_CONTROL_SOURCE: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
void *k_alloc(size_t size);\n\
void k_free(void *p);\n\
void scalar_flag_control(unsigned int n) {\n\
    void *h = k_alloc(8);\n\
    n = 3;\n\
    for (; n > 0; n--) { }\n\
    k_free(h);\n\
}\n";

// `size_t` through `__SIZE_TYPE__`: the same text under LP64 and LLP64.
const INTERIOR_REFUSED_SOURCE: &str = "\
typedef __SIZE_TYPE__ size_t;\n\
typedef struct msgpack_sbuffer {\n\
    size_t size;\n\
    char *data;\n\
    size_t alloc;\n\
} msgpack_sbuffer;\n\
void *k_alloc(size_t size);\n\
void sbuf_init(msgpack_sbuffer *sbuf);\n\
int sbuf_write(void *data, const char *buf, size_t len);\n\
void interior_refused_leak(char **out_slot) {\n\
    msgpack_sbuffer sbuf;\n\
    void *leak = k_alloc(8);\n\
    sbuf_init(&sbuf);\n\
    sbuf_write(&sbuf, \"x\", 1);\n\
    *out_slot = sbuf.data;\n\
    (void)leak;\n\
}\n";

// `size_t` through `__SIZE_TYPE__`: the same text under LP64 and LLP64.
const DESCRIPTOR_PROTOCOL_SOURCE: &str = "\
struct mk_event_loop;\n\
struct mk_event { int fd; int mask; };\n\
struct chan { int ch[2]; struct mk_event_loop *evl; struct mk_event event; };\n\
void *ev_alloc(__SIZE_TYPE__ n);\n\
void chan_protocols(void *c);\n\
int mk_event_channel_destroy(struct mk_event_loop *loop, int r_fd, int w_fd, void *data);\n\
void descriptor_cell_protocol_leak(struct chan *s) {\n\
    void *leak = ev_alloc(8);\n\
    if (s->ch[0] != -1) {\n\
        mk_event_channel_destroy(s->evl, s->ch[0], s->ch[1], &s->event);\n\
    }\n\
    (void)leak;\n\
}\n";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent leak-witness census replay test: {reason}");
            false
        }
    }
}

fn generic_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "resource_kinds_generic.qcore".to_owned(),
        GENERIC_CONTRACTS.to_owned(),
    )]))
    .expect("generic contracts load")
}

fn interior_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "resource_kinds_generic.qcore".to_owned(),
            GENERIC_CONTRACTS.to_owned(),
        ),
        ("interior.qv".to_owned(), INTERIOR_CONTRACTS.to_owned()),
    ]))
    .expect("interior contracts load")
}

fn protocol_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("protocols.qv".to_owned(), PROTOCOL_CONTRACTS.to_owned()),
        (
            "monkey/event_loop.qv".to_owned(),
            include_str!(
                "../../../providers/qcore-provider-libevent/contracts/monkey/event_loop.qv"
            )
            .to_owned(),
        ),
    ]))
    .expect("protocol contracts load")
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("fixture projects partially")
        }
    }
}

fn analyze(
    source: &str,
    entry: &str,
    contracts: &ResourceContracts,
) -> (AnalysisStatus, Vec<LegacyDiagnosticKind>) {
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = &summary_of(&outcome).functions[entry];
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{source}"),
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    (
        result.status,
        result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    )
}

/// All three drift-prone shapes (nonzero scalar flags, interior refused
/// operands, descriptor cell protocol edges) plus a `Safe` control analyse
/// with no verdict drift; under `--features indirect-census` with
/// `QCORE_LEAK_WITNESS` set, the census replay passes the settled-state
/// agreement assertion and emits settled witnesses for every leak fixture.
#[test]
fn census_replay_agrees_across_scalar_flags_interior_refusals_and_cell_protocols() {
    if !clang_available() {
        return;
    }

    #[cfg(feature = "indirect-census")]
    let witness_path = {
        let path = std::env::temp_dir().join(format!(
            "qcore_leak_witness_census_replay_{}.jsonl",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        // SAFETY: dedicated integration test binary; no concurrent threads
        // mutate environment variables during this single test.
        unsafe {
            std::env::set_var("QCORE_LEAK_WITNESS", &path);
        }
        path
    };

    let (status, kinds) = analyze(SCALAR_FLAG_SOURCE, "scalar_flag_leak", &generic_contracts());
    assert_eq!(status, AnalysisStatus::Unsafe, "{kinds:?}");
    assert!(
        kinds
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "scalar_flag_leak should report a Leak: {kinds:?}"
    );

    let (status, kinds) = analyze(
        SCALAR_FLAG_CONTROL_SOURCE,
        "scalar_flag_control",
        &generic_contracts(),
    );
    assert_eq!(status, AnalysisStatus::Safe, "{kinds:?}");
    assert!(kinds.is_empty(), "{kinds:?}");

    let (status, kinds) = analyze(
        INTERIOR_REFUSED_SOURCE,
        "interior_refused_leak",
        &interior_contracts(),
    );
    assert_eq!(status, AnalysisStatus::Unsafe, "{kinds:?}");
    let leak_count = kinds
        .iter()
        .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
        .count();
    assert_eq!(
        leak_count, 1,
        "only `leak` should be reported (sbuf.data is withdrawn by apply_interior): {kinds:?}"
    );

    let (status, kinds) = analyze(
        DESCRIPTOR_PROTOCOL_SOURCE,
        "descriptor_cell_protocol_leak",
        &protocol_contracts(),
    );
    assert_eq!(status, AnalysisStatus::Unsafe, "{kinds:?}");
    assert!(
        kinds
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "descriptor_cell_protocol_leak should report a Leak: {kinds:?}"
    );

    #[cfg(feature = "indirect-census")]
    {
        let content = std::fs::read_to_string(&witness_path)
            .expect("QCORE_LEAK_WITNESS file should be written");
        let _ = std::fs::remove_file(&witness_path);

        let witnesses: Vec<serde_json::Value> = content
            .lines()
            .map(|line| serde_json::from_str(line).expect("valid witness JSON line"))
            .filter(|value: &serde_json::Value| value.get("record").is_none())
            .collect();

        for expected in [
            "scalar_flag_leak",
            "interior_refused_leak",
            "descriptor_cell_protocol_leak",
        ] {
            let matching: Vec<&serde_json::Value> = witnesses
                .iter()
                .filter(|value| value.get("function").and_then(|v| v.as_str()) == Some(expected))
                .collect();
            assert!(
                !matching.is_empty(),
                "expected at least one witness for {expected}, got: {witnesses:?}"
            );
            assert!(
                matching.iter().any(|value| {
                    value.get("settled").and_then(|v| v.as_bool()) == Some(true)
                        && value
                            .get("path")
                            .and_then(|v| v.as_array())
                            .is_some_and(|path| !path.is_empty())
                }),
                "expected a settled witness with a non-empty path for {expected}, got: {matching:?}"
            );
        }
    }
}

/// Every case above, replayed and pinned by
/// `locks/leak_witness_census_replay.verdicts.lock`. The inline assertions stay as
/// written.
/// The census build writes one witness file per process, so the replay runs
/// only without it.
#[cfg(not(feature = "indirect-census"))]
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "leak_witness_census_replay",
        "each fixture entry",
        "leak_witness_census_replay",
        &verdict_lock::canonical_contracts_sha256(&[
            ("resource_kinds_generic.qv", GENERIC_CONTRACTS),
            ("interior.qv", INTERIOR_CONTRACTS),
            ("protocol.qv", PROTOCOL_CONTRACTS),
        ]),
        &[(
            "census_replay_agrees_across_scalar_flags_interior_refusals_and_cell_protocols",
            census_replay_agrees_across_scalar_flags_interior_refusals_and_cell_protocols as fn(),
        )],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/leak_witness_census_replay.verdicts.lock"
    ));
}
