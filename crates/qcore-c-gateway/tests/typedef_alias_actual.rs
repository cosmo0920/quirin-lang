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

//! Card FQ-12 (follow-up CG10-W44-TYPEDEF-DEFINING-BASE-ACTUAL, gateway rule
//! 61a): rule W44 reads a pointer member actual `B->F` through a base declared
//! `A * B` with a struct alias the shared reader answers `Opaque` for
//! (`docs/reports/fq-12-cg10-w44-typedef-defining-base-actual/`).
//!
//! The declarations are the production provider modules, byte for byte; the
//! bodies are held-out fixtures of librdkafka's message-set compressors
//! (`rdkafka_msgset_writer.c`, Fluent Bit `046accf6`) and of every refusal the
//! rule keeps. They are not claims about any upstream body.

use std::collections::BTreeMap;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/text.rs"]
mod text;
use text::normalize_newlines;

const LIBC_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");
const RDKAFKA: &str = include_str!(
    "../../../providers/qcore-provider-librdkafka/contracts/librdkafka/compress_out.qv"
);

/// librdkafka's writer is a defining alias (`rdkafka_msgset_writer.c:50-94`)
/// holding a nested `struct { … } msetw_firstmsg;`, which the shared record
/// reader refuses whole (rule 61a (2) reads its top-level pointer members);
/// `flat_t` is a defining alias the shared reader reads completely;
/// `fwd_t` is a forward alias beside its defining one (`rdkafka.h`'s shape),
/// `uw_t` a union alias and `pw_t` a pointer alias.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t; \
typedef struct rd_kafka_broker_s rd_kafka_broker_t; typedef struct rd_slice_s rd_slice_t; \
typedef enum { RD_KAFKA_RESP_ERR__BAD_MSG = -199, RD_KAFKA_RESP_ERR_NO_ERROR = 0 } rd_kafka_resp_err_t; \
void *malloc(size_t size); void free(void *ptr); \
rd_kafka_resp_err_t rd_kafka_gzip_compress(rd_kafka_broker_t *rkb, int comp_level, rd_slice_t *slice, \
  void **outbuf, size_t *outlenp); \
rd_kafka_resp_err_t rd_kafka_snappy_compress_slice(rd_kafka_broker_t *rkb, rd_slice_t *slice, \
  void **outbuf, size_t *outlenp); \
rd_kafka_resp_err_t rd_kafka_lz4_compress(rd_kafka_broker_t *rkb, int proper_hc, int comp_level, \
  rd_slice_t *slice, void **outbuf, size_t *outlenp); \
rd_kafka_resp_err_t uncontracted_compress(rd_kafka_broker_t *rkb, rd_slice_t *slice, \
  void **outbuf, size_t *outlenp); \
struct iovec { void *iov_base; size_t iov_len; }; \
typedef struct rd_kafka_msgset_writer_s { rd_kafka_broker_t *msetw_rkb; int msetw_MsgVersion; \
  int level; struct { size_t of; long long timestamp; } msetw_firstmsg; } rd_kafka_msgset_writer_t; \
typedef struct flat_s { rd_kafka_broker_t *msetw_rkb; int level; } flat_t; \
typedef struct fwd_s fwd_t; typedef struct fwd_s { rd_kafka_broker_t *rkb; } fwd_t; \
typedef union uw_u { rd_kafka_broker_t *msetw_rkb; int level; } uw_t; \
typedef struct pw_s { rd_kafka_broker_t *msetw_rkb; } *pw_t;\n";

fn production() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("libc/memory.qv".to_owned(), normalize_newlines(LIBC_MEMORY)),
        (
            "librdkafka/compress_out.qv".to_owned(),
            normalize_newlines(RDKAFKA),
        ),
    ]))
    .unwrap_or_else(|error| panic!("production contract text rejected: {error}"))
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
}

fn run(source: &str) -> Run {
    run_with(DECLARATIONS, &production(), source)
}

fn run_with(declarations: &str, contracts: &ResourceContracts, source: &str) -> Run {
    let text = format!("{declarations}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        contracts,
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
    }
}

const GATE: &str = "indirect memory access is outside the resource projection";

/// The measured shapes: gzip and lz4 (without their `comp_level` chain
/// declaration), snappy, and a local and a forward-plus-defining alias.
const ACCEPTED: &[(&str, &str)] = &[
    (
        "gzip",
        "int subject(rd_kafka_msgset_writer_t *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_gzip_compress(msetw->msetw_rkb, 1, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "snappy",
        "int subject(rd_kafka_msgset_writer_t *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        // The scalar `?:` actual is read by rule 10k's typed actual (Clang's
        // types), which this rule does not change.
        "lz4",
        "int subject(rd_kafka_msgset_writer_t *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_lz4_compress(msetw->msetw_rkb, msetw->msetw_MsgVersion >= 1 ? 1 : 0, \
             1, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "a completely read defining alias",
        "int subject(flat_t *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "a local copy of a formal",
        "int subject(void *opaque, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_msgset_writer_t *w = opaque; rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(w->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "a forward and a defining alias",
        "int subject(fwd_t *f, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(f->rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    // Card W44-CHAIN-TYPEDEF-ROOT resolves the defining alias, qualified or not.
    (
        "a qualified declaration",
        "int subject(const rd_kafka_msgset_writer_t *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
];

/// Every shape the rule leaves refused: each keeps the gate's refusal (or
/// another non-`Safe` answer), exactly as before the rule.
const REFUSED: &[(&str, &str)] = &[
    (
        "a union alias",
        "int subject(uw_t *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "a pointer alias",
        "int subject(pw_t msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "a base redeclared in an inner scope",
        "int subject(rd_kafka_msgset_writer_t *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err = RD_KAFKA_RESP_ERR_NO_ERROR; \
           { rd_kafka_msgset_writer_t *msetw = 0; } \
           err = rd_kafka_snappy_compress_slice(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "an uncontracted callee",
        "int subject(rd_kafka_msgset_writer_t *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = uncontracted_compress(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
];

#[test]
fn the_measured_shapes_read_through_a_struct_alias_are_safe() {
    if !clang_available() {
        return;
    }
    for (label, source) in ACCEPTED {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Safe, "{label}: {run:?}");
    }
}

#[test]
fn every_other_alias_spelling_keeps_its_refusal() {
    if !clang_available() {
        return;
    }
    for (label, source) in REFUSED {
        let run = run(source);
        assert_ne!(run.status, AnalysisStatus::Safe, "{label}: {run:?}");
    }
}

#[test]
fn the_rejected_spellings_keep_the_gates_text() {
    if !clang_available() {
        return;
    }
    // The union and pointer aliases keep exactly the gate's text; the
    // redeclared base (W44-CHAIN-TYPEDEF-ROOT) is refused for its shadowing.
    for (label, source) in &REFUSED[..2] {
        let run = run(source);
        assert!(
            run.descriptions.iter().any(|text| text == GATE),
            "{label}: {run:?}"
        );
    }
}

#[test]
fn a_release_keeps_its_own_route() {
    if !clang_available() {
        return;
    }
    // Rule 61a reads only at a position that admits a read. A nullable
    // release of an alias-spelled member is decided by the member-release
    // route (MEMBER-RELEASE-UNTYPED-BASE, Clang's agreement on the base),
    // exactly as before the rule; it agrees with the keyword spelling.
    let aliased = run("void subject(rd_kafka_msgset_writer_t *msetw) { free(msetw->msetw_rkb); }");
    let keyword =
        run("void subject(struct rd_kafka_msgset_writer_s *msetw) { free(msetw->msetw_rkb); }");
    assert_eq!(aliased.status, keyword.status, "{aliased:?} {keyword:?}");
}

#[test]
fn the_base_keeps_its_typed_read_obligation() {
    if !clang_available() {
        return;
    }
    // A base this body allocated and released: the typed read of W43 sees a
    // released identity, so the call is never `Safe`.
    let run = run("int subject(rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_msgset_writer_t *w = malloc(sizeof *w); rd_kafka_resp_err_t err; \
           if (w == 0) return -1; \
           w->msetw_rkb = 0; free(w); \
           err = rd_kafka_snappy_compress_slice(w->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }");
    assert_ne!(run.status, AnalysisStatus::Safe, "{run:?}");
}

/// Controls that are neither the measured shapes nor refusals: the keyword
/// spelling of the measured call, a release of an alias-spelled member and its
/// keyword spelling, and a base this body released.
const CONTROLS: &[(&str, &str)] = &[
    (
        // Card CG10-W44-NESTED-RECORD-KEYWORD-BASE: the keyword spelling of the
        // measured writer now shares rule 61a (2)'s partial-record reading for
        // top-level pointer members and is `Safe`.
        "keyword_spelling_gzip",
        "int subject(struct rd_kafka_msgset_writer_s *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_gzip_compress(msetw->msetw_rkb, 1, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "keyword_spelling_snappy",
        "int subject(struct rd_kafka_msgset_writer_s *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "keyword_spelling_local",
        "int subject(void *opaque, rd_slice_t *slice, struct iovec *ciov) { \
           struct rd_kafka_msgset_writer_s *w = opaque; rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(w->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "keyword_spelling_union_refused",
        "int subject(union uw_u *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = rd_kafka_snappy_compress_slice(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "keyword_spelling_released_base_refused",
        "int subject(rd_slice_t *slice, struct iovec *ciov) { \
           struct rd_kafka_msgset_writer_s *w = malloc(sizeof *w); rd_kafka_resp_err_t err; \
           if (w == 0) return -1; \
           w->msetw_rkb = 0; free(w); \
           err = rd_kafka_snappy_compress_slice(w->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "keyword_spelling_uncontracted_callee_refused",
        "int subject(struct rd_kafka_msgset_writer_s *msetw, rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_resp_err_t err; \
           err = uncontracted_compress(msetw->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
    (
        "release_alias_spelling",
        "void subject(rd_kafka_msgset_writer_t *msetw) { free(msetw->msetw_rkb); }",
    ),
    (
        "release_keyword_spelling",
        "void subject(struct rd_kafka_msgset_writer_s *msetw) { free(msetw->msetw_rkb); }",
    ),
    (
        "released_base_refused",
        "int subject(rd_slice_t *slice, struct iovec *ciov) { \
           rd_kafka_msgset_writer_t *w = malloc(sizeof *w); rd_kafka_resp_err_t err; \
           if (w == 0) return -1; \
           w->msetw_rkb = 0; free(w); \
           err = rd_kafka_snappy_compress_slice(w->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           return (err ? -1 : 0); }",
    ),
];

#[test]
fn keyword_spelling_nested_record_positive_and_negative_controls() {
    if !clang_available() {
        return;
    }
    // Positive: keyword-spelled `struct TAG *` base whose body has a nested
    // struct definition reads its top-level pointer member.
    for id in [
        "keyword_spelling_gzip",
        "keyword_spelling_snappy",
        "keyword_spelling_local",
    ] {
        let (_, source) = CONTROLS.iter().find(|(k, _)| *k == id).unwrap();
        let res = run(source);
        assert_eq!(res.status, AnalysisStatus::Safe, "{id}: {res:?}");
    }
    // Negative: union base, released (custody-bearing) base, and uncontracted
    // callee all stay non-Safe fail-closed.
    for id in [
        "keyword_spelling_union_refused",
        "keyword_spelling_released_base_refused",
        "keyword_spelling_uncontracted_callee_refused",
    ] {
        let (_, source) = CONTROLS.iter().find(|(k, _)| *k == id).unwrap();
        let res = run(source);
        assert_ne!(res.status, AnalysisStatus::Safe, "{id}: {res:?}");
    }
    // Negative: custody-bearing base whose member was released before the call.
    let released_member = run("int subject(rd_slice_t *slice, struct iovec *ciov) { \
           struct rd_kafka_msgset_writer_s *w = malloc(sizeof *w); rd_kafka_resp_err_t err; \
           if (w == 0) return -1; \
           w->msetw_rkb = malloc(8); \
           free(w->msetw_rkb); \
           err = rd_kafka_snappy_compress_slice(w->msetw_rkb, slice, &ciov->iov_base, &ciov->iov_len); \
           free(w); \
           return (err ? -1 : 0); }");
    assert_ne!(
        released_member.status,
        AnalysisStatus::Safe,
        "{released_member:?}"
    );
}

/// Integration fix (FL-05 cast boundary): the fixture of FL-05's cast
/// controls (`fl_05_typed_actual_cast_sizeof.rs`), whose base is a defining
/// struct alias, with FL-05's fixture contracts (`d_len` borrows a
/// `const void *`).
const CAST_DECLARATIONS: &str = "\
__SIZE_TYPE__ d_len(const void *s); \
typedef union { char b[40]; long long a; } mtx_t; \
typedef struct t { mtx_t lock; int cnt; char *name; void *data; struct t *next; } t_t;\n";

const CAST_DESCRIPTOR: &str = include_str!("fixtures/contracts/descriptor_generic.qv");
const CAST_DERIVED: &str = include_str!("fixtures/contracts/derived_result_generic.qv");

fn cast_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "descriptor_generic.qv".to_owned(),
            CAST_DESCRIPTOR.to_owned(),
        ),
        (
            "derived_result_generic.qv".to_owned(),
            CAST_DERIVED.to_owned(),
        ),
    ]))
    .expect("the fixture contracts load")
}

/// A cast rule 10k's FL-05 amendment refuses (a `union` pointee, a
/// `punned-view`) over an alias-spelled base: hook H-U (rule 12h (3)) removes
/// it and lowers `d_len(t->data)`, which rule 61a must not read, so the
/// statement keeps the gate's refusal. Before the fix both were `Safe`. The
/// keyword spelling of the union cast is rule 12h's own reading, which rule
/// 61a does not decide: pinned `Safe` as measured by the fix (H-U removed the
/// view and W44 read `struct t *`), it is `Unknown` since card R12H-NARROW
/// narrowed H-U's place-view table to FL-05's (`r12h_narrow_place_view.rs`).
const CAST_CONTROLS: &[(&str, &str)] = &[
    (
        "cast_union_pointee_alias_base_refused",
        "int subject(t_t *t) { d_len((mtx_t *)t->data); return 0; }",
    ),
    (
        "cast_punned_view_alias_base_refused",
        "int subject(t_t *t) { d_len((int *)t->next); return 0; }",
    ),
    (
        "cast_union_pointee_keyword_base",
        "int subject(struct t *t) { d_len((mtx_t *)t->data); return 0; }",
    ),
];

#[test]
fn a_cast_the_typed_actual_refuses_is_never_read_through_the_alias() {
    if !clang_available() {
        return;
    }
    let contracts = cast_contracts();
    for (label, source) in CAST_CONTROLS {
        let run = run_with(CAST_DECLARATIONS, &contracts, source);
        assert_ne!(run.status, AnalysisStatus::Safe, "{label}: {run:?}");
        assert!(
            run.descriptions.iter().any(|text| text == GATE),
            "{label}: {run:?}"
        );
    }
}

/// Every case's verdict, complete diagnostic vector, source digest and
/// contract digest, pinned by `locks/typedef_alias_actual.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("libc/memory.qv", LIBC_MEMORY),
        ("librdkafka/compress_out.qv", RDKAFKA),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("typedef_alias_actual");
    let named = |prefix: &str, label: &str| {
        let slug = label
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
            .collect::<String>();
        format!("{prefix}_{slug}")
    };
    let cases = ACCEPTED
        .iter()
        .map(|(label, source)| (named("accepted", label), *source))
        .chain(
            REFUSED
                .iter()
                .map(|(label, source)| (named("refused", label), *source)),
        )
        .chain(
            CONTROLS
                .iter()
                .map(|(label, source)| ((*label).to_owned(), *source)),
        )
        .collect::<Vec<_>>();
    for (id, source) in &cases {
        let measured = run(source);
        let verdict = match measured.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            id.as_str(),
            "subject",
            "libc_memory+librdkafka_compress_out",
            &contracts_sha,
            &format!("{DECLARATIONS}\n{source}\n"),
            verdict,
            measured.descriptions,
        );
    }
    let cast_contracts = cast_contracts();
    let cast_sha = verdict_lock::canonical_contracts_sha256(&[
        ("descriptor_generic.qv", CAST_DESCRIPTOR),
        ("derived_result_generic.qv", CAST_DERIVED),
    ]);
    for (id, source) in CAST_CONTROLS {
        let measured = run_with(CAST_DECLARATIONS, &cast_contracts, source);
        let verdict = match measured.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        session.record(
            *id,
            "subject",
            "descriptor_generic+derived_result_generic",
            &cast_sha,
            &format!("{CAST_DECLARATIONS}\n{source}\n"),
            verdict,
            measured.descriptions,
        );
    }
    assert_eq!(session.len(), 23);
    session.verify_or_emit(include_str!("locks/typedef_alias_actual.verdicts.lock"));
}
