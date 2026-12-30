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

//! Card FQ-34 (`OPENSSL-DESCRIPTOR-RETENTION`, gateway rule 12t, amended in
//! place; contract specification §C04.14): a retained descriptor.
//!
//! `d_keep_fd(state, fd)` states `resource_retained_by(fd, state)` on an
//! `i32` carrying `resource_kind(fd, descriptor)` (the shape `SSL_set_fd`
//! states). The caller's descriptor in a frame holder outlives it; a tracked
//! descriptor in a frame or tracked holder is recorded until the holder is
//! reset or released, and closing it first refuses; a constant (`0`
//! included), arithmetic, an untested sentinel, a caller-supplied holder and
//! the `global` holder are undecided.
//!
//! The declarations are synthetic `d_*` fixtures
//! (`fixtures/contracts/retained_descriptor.qv`): a `Safe` here is `Safe`
//! over them and promotes nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const PRELUDE: &str = "\
struct st { int fd; };
void *d_alloc(__SIZE_TYPE__ n); void d_free(void *p);
int d_open(const char *path); int d_close(int fd);
int d_keep_fd(struct st *state, int fd); void d_global_fd(int fd);
void d_reset(struct st *state);
int d_keep(struct st *state, const char *src);
";

const SOURCE: &str = "\
void caller_fd_in_frame(int fd) { struct st s; d_keep_fd(&s, fd); d_reset(&s); }
void caller_fd_in_frame_unreset(int fd) { struct st s; d_keep_fd(&s, fd); }
void tracked_fd_reset_then_closed(void) { struct st s; int fd = d_open(\"x\"); if (fd < 0) return; d_keep_fd(&s, fd); d_reset(&s); d_close(fd); }
void tracked_fd_holder_freed_then_closed(void) { struct st *h = d_alloc(8); int fd; if (!h) return; fd = d_open(\"x\"); if (fd < 0) { d_free(h); return; } d_keep_fd(h, fd); d_free(h); d_close(fd); }
void caller_fd_holder_freed(int fd) { struct st *h = d_alloc(8); if (!h) return; d_keep_fd(h, fd); d_free(h); }
void tracked_fd_closed_while_held(void) { struct st s; int fd = d_open(\"x\"); if (fd < 0) return; d_keep_fd(&s, fd); d_close(fd); d_reset(&s); }
void tracked_fd_closed_while_heap_held(void) { struct st *h = d_alloc(8); int fd; if (!h) return; fd = d_open(\"x\"); if (fd < 0) { d_free(h); return; } d_keep_fd(h, fd); d_close(fd); d_free(h); }
struct st *caller_fd_holder_escapes(int fd) { struct st *h = d_alloc(8); if (!h) return 0; d_keep_fd(h, fd); return h; }
void constant_zero(void) { struct st s; d_keep_fd(&s, 0); d_reset(&s); }
void constant_minus_one(void) { struct st s; d_keep_fd(&s, -1); d_reset(&s); }
void arithmetic_actual(int fd) { struct st s; d_keep_fd(&s, fd + 1); d_reset(&s); }
void member_actual(struct st *c) { struct st s; d_keep_fd(&s, c->fd); d_reset(&s); }
void untested_sentinel(void) { struct st s; int fd = d_open(\"x\"); d_keep_fd(&s, fd); d_reset(&s); if (fd >= 0) d_close(fd); }
void caller_holder(struct st *state, int fd) { d_keep_fd(state, fd); }
void global_holder(int fd) { d_global_fd(fd); }
void global_holder_constant(void) { d_global_fd(0); }
void rebound_formal(int fd) { struct st s; fd = 3; d_keep_fd(&s, fd); d_reset(&s); }
void caller_fd_closed_while_held(int fd) { struct st s; d_keep_fd(&s, fd); d_close(fd); d_reset(&s); }
void pointer_null_constant_control(void) { struct st s; d_keep(&s, 0); d_reset(&s); }
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent retention descriptor test: {reason}");
            false
        }
    }
}

const CONTRACTS: &str = include_str!("fixtures/contracts/retained_descriptor.qv");

/// The OpenSSL user crate's modules as shipped: `SSL_set_fd` in `ssl_io.qv`,
/// `SSL_new` and `SSL_free` in `ssl.qv`, and the slot setters the BIO slot
/// invocations and the frees read.
const OPENSSL_MODULES: &[(&str, &str)] = &[
    (
        "ssl.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/ssl.qv"),
    ),
    (
        "ssl_ctx.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/ssl_ctx.qv"),
    ),
    (
        "ssl_io.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/ssl_io.qv"),
    ),
    (
        "ssl_handshake.qv",
        include_str!(
            "../../../providers/quirin-provider-openssl/contracts/openssl/ssl_handshake.qv"
        ),
    ),
    (
        "bio_slots.qv",
        include_str!("../../../providers/quirin-provider-openssl/contracts/openssl/bio_slots.qv"),
    ),
    (
        "ssl_handshake_setters.qv",
        include_str!(
            "../../../providers/quirin-provider-openssl/contracts/openssl/ssl_handshake_setters.qv"
        ),
    ),
    (
        "x509_store_slots.qv",
        include_str!(
            "../../../providers/quirin-provider-openssl/contracts/openssl/x509_store_slots.qv"
        ),
    ),
    (
        "teardown_slots.qv",
        include_str!(
            "../../../providers/quirin-provider-openssl/contracts/openssl/teardown_slots.qv"
        ),
    ),
];

/// The public headers' view, the prototypes as the pinned headers give them,
/// and two callers: the caller's SSL keeps the caller's descriptor
/// (`set_fd`, a holder this body cannot decide), and a Monkey
/// `context_new`-shaped constructor returns the SSL still holding it.
const OPENSSL_SOURCE: &str = "\
typedef struct ssl_ctx_st SSL_CTX;
typedef struct ssl_st SSL;
SSL *SSL_new(SSL_CTX *ctx);
void SSL_free(SSL *ssl);
int SSL_set_fd(SSL *s, int fd);
void SSL_set_accept_state(SSL *s);
int set_fd(SSL *s, int fd) { return SSL_set_fd(s, fd); }
SSL *context_new(SSL_CTX *c, int fd) { SSL *ssl = SSL_new(c); if (!ssl) return 0; SSL_set_fd(ssl, fd); SSL_set_accept_state(ssl); return ssl; }
";

fn openssl_contracts() -> qcore_schemas::contract::ResourceContracts {
    load_resource_contract_sources(
        &OPENSSL_MODULES
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect(),
    )
    .expect("the crate's modules load")
}

/// `(status, unsupported descriptions, lock keys)` of the OpenSSL callers.
#[allow(clippy::type_complexity)]
fn openssl_rows() -> BTreeMap<String, (AnalysisStatus, Vec<String>, Vec<String>)> {
    let contracts = openssl_contracts();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: OPENSSL_SOURCE,
            ..Default::default()
        },
        "set_fd",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}"));
    summarize(&outcome)
}

fn text() -> String {
    format!("{PRELUDE}\n{SOURCE}\n")
}

/// `(status, unsupported descriptions, every diagnostic as a lock key)` of
/// every row of the fixture unit.
#[allow(clippy::type_complexity)]
fn rows() -> BTreeMap<String, (AnalysisStatus, Vec<String>, Vec<String>)> {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "retained_descriptor.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixture contracts load");
    let text = text();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "caller_fd_in_frame",
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    summarize(&outcome)
}

/// Every row of an analysed unit, as `(status, unsupported descriptions,
/// every diagnostic as a lock key)`.
#[allow(clippy::type_complexity)]
fn summarize(
    outcome: &UnrestrictedLegacyResult,
) -> BTreeMap<String, (AnalysisStatus, Vec<String>, Vec<String>)> {
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            let unsupported = row
                .diagnostics
                .iter()
                .filter_map(|diagnostic| match &diagnostic.kind {
                    LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                    _ => None,
                })
                .collect();
            let mut keys = row
                .diagnostics
                .iter()
                .map(|diagnostic| match &diagnostic.kind {
                    LegacyDiagnosticKind::Unsupported { description } => {
                        format!("unsupported:{description}")
                    }
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>();
            keys.sort();
            keys.dedup();
            (name.clone(), (row.status, unsupported, keys))
        })
        .collect()
}

/// The descriptor retention is withheld from the function map and carries
/// its kind in the retention, not in the custody contract.
#[test]
fn the_declaration_is_withheld_and_marked_descriptor() {
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "retained_descriptor.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the fixture contracts load");
    assert!(contracts.contract("d_keep_fd").is_none());
    let keep = contracts
        .retaining_contract("d_keep_fd")
        .expect("retaining");
    assert!(keep.retentions.iter().all(|retention| retention.descriptor));
    assert!(keep.contract.parameter_kinds.is_empty());
    let pointer = contracts.retaining_contract("d_keep").expect("retaining");
    assert!(
        pointer
            .retentions
            .iter()
            .all(|retention| !retention.descriptor)
    );
}

/// The caller's descriptor in a frame holder outlives it; a tracked
/// descriptor whose holder is reset or released before it is closed is
/// safe; the caller's descriptor in a tracked holder released in the body is
/// safe.
#[test]
fn a_descriptor_that_outlives_its_holder_is_safe() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "caller_fd_in_frame",
        "caller_fd_in_frame_unreset",
        "tracked_fd_reset_then_closed",
        "tracked_fd_holder_freed_then_closed",
        "caller_fd_holder_freed",
    ] {
        let (status, leaves, keys) = &rows[name];
        assert_eq!(*status, AnalysisStatus::Safe, "{name}: {leaves:?} {keys:?}");
    }
}

/// Closing a held descriptor refuses (never accused), and so does a tracked
/// holder still holding at the exit.
#[test]
fn closing_a_held_descriptor_or_escaping_its_holder_refuses() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for (name, reason) in [
        (
            "tracked_fd_closed_while_held",
            "retention-released-while-held",
        ),
        (
            "tracked_fd_closed_while_heap_held",
            "retention-released-while-held",
        ),
        ("caller_fd_holder_escapes", "retention-undecided"),
    ] {
        let (status, leaves, keys) = &rows[name];
        assert_eq!(
            *status,
            AnalysisStatus::Unknown,
            "{name}: {leaves:?} {keys:?}"
        );
        assert!(
            leaves.iter().any(|leaf| leaf.contains(reason)),
            "{name}: {leaves:?}"
        );
    }
}

/// A constant (`0` is standard input, not "no object"), arithmetic, a
/// member, an untested sentinel, a rebound formal, a caller-supplied holder
/// and the `global` holder are undecided, and closing the caller's own
/// descriptor while a frame holder keeps it is refused (the close of an
/// untracked formal); the pointer control shows the pointer reading of `0`
/// is unchanged.
#[test]
fn every_other_descriptor_actual_is_undecided() {
    if !clang_available() {
        return;
    }
    let rows = rows();
    for name in [
        "constant_zero",
        "constant_minus_one",
        "arithmetic_actual",
        "member_actual",
        "untested_sentinel",
        "caller_holder",
        "global_holder",
        "global_holder_constant",
        "rebound_formal",
        "caller_fd_closed_while_held",
    ] {
        let (status, leaves, keys) = &rows[name];
        assert_ne!(*status, AnalysisStatus::Safe, "{name}: {leaves:?} {keys:?}");
        assert_ne!(
            *status,
            AnalysisStatus::Unsafe,
            "{name}: {leaves:?} {keys:?}"
        );
    }
    for name in [
        "constant_zero",
        "constant_minus_one",
        "arithmetic_actual",
        "untested_sentinel",
        "caller_holder",
        "global_holder",
        "global_holder_constant",
        "rebound_formal",
    ] {
        let (status, leaves, keys) = &rows[name];
        assert_eq!(
            *status,
            AnalysisStatus::Pending,
            "{name}: {leaves:?} {keys:?}"
        );
        assert!(
            leaves
                .iter()
                .any(|leaf| leaf.contains("retention-undecided")),
            "{name}: {leaves:?}"
        );
    }
    for name in ["member_actual", "caller_fd_closed_while_held"] {
        let (status, leaves, keys) = &rows[name];
        assert_eq!(
            *status,
            AnalysisStatus::Unknown,
            "{name}: {leaves:?} {keys:?}"
        );
    }
    let (status, leaves, _) = &rows["pointer_null_constant_control"];
    assert_eq!(*status, AnalysisStatus::Safe, "{leaves:?}");
}

/// The shipped `SSL_set_fd` is a descriptor retention by the SSL, withheld
/// from the function map.
#[test]
fn the_shipped_ssl_set_fd_retains_the_descriptor_in_the_ssl() {
    let contracts = openssl_contracts();
    assert!(contracts.contract("SSL_set_fd").is_none());
    let set_fd = contracts
        .retaining_contract("SSL_set_fd")
        .expect("retaining");
    assert_eq!(set_fd.retentions.len(), 1);
    let retention = set_fd.retentions[0];
    assert!(retention.descriptor);
    assert_eq!(retention.retained, 1);
    assert_eq!(
        retention.holder,
        qcore_schemas::retained_by::RetentionHolder::Parameter { index: 0 }
    );
    assert!(set_fd.contract.parameter_kinds.is_empty());
}

/// A caller's SSL keeping the caller's descriptor, and a constructor
/// returning the SSL still holding it, are never `Safe`: the holder may
/// outlive the descriptor. Without a run's member facts the call's BIO slot
/// invocations refuse first (`callback-member-open`); either refusal keeps
/// the row `Unknown`, never `Unsafe`.
#[test]
fn an_ssl_keeping_the_descriptor_past_the_frame_is_never_safe() {
    if !clang_available() {
        return;
    }
    let rows = openssl_rows();
    for name in ["set_fd", "context_new"] {
        let (status, leaves, keys) = &rows[name];
        assert_eq!(
            *status,
            AnalysisStatus::Unknown,
            "{name}: {leaves:?} {keys:?}"
        );
        assert!(
            leaves.iter().any(|leaf| {
                leaf.contains("retention-undecided") || leaf.contains("callback-member-open")
            }),
            "{name}: {leaves:?}"
        );
    }
}

/// The fixture rows' verdicts, pinned by
/// `locks/retention_descriptor.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("retained_descriptor.qcore", CONTRACTS)]);
    let text = text();
    let mut session = verdict_lock::VerdictLockSession::new("retention_descriptor");
    for (name, (status, _, keys)) in rows() {
        let verdict = match status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            name.clone(),
            name,
            "retained_descriptor",
            &contracts_sha,
            &text,
            verdict,
            keys,
        );
    }
    let openssl_sha = verdict_lock::canonical_contracts_sha256(OPENSSL_MODULES);
    for (name, (status, _, keys)) in openssl_rows() {
        let verdict = match status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            format!("openssl::{name}"),
            name,
            "openssl_crate",
            &openssl_sha,
            OPENSSL_SOURCE,
            verdict,
            keys,
        );
    }
    assert_eq!(session.len(), 21);
    session.verify_or_emit(include_str!("locks/retention_descriptor.verdicts.lock"));
}
