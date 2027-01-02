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

//! Card K3-SELF-OR-LITERAL-ERRMSG-STORE (gateway rule 10v amended): nanopb's
//! `PB_SET_ERROR` store (the place's own value or a string literal) and its
//! `PB_RETURN_ERROR` return comma, end to end through the custody gateway
//! (route G).
//!
//! Every `Safe` here is `Safe` over the synthetic `q_*` fixture contracts and
//! promotes nothing; every `Safe` certificate is rechecked by the harness.
//! Every case's verdict, diagnostics and digests are also pinned by
//! `locks/k3_self_or_literal_errmsg_store.verdicts.lock`.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;

/// nanopb's stream, as `pb.h` declares it (the callback and state members
/// spelled as plain pointers).
const S: &str = "struct pb_istream_s { const char *errmsg; void *state; char *buf; int n; };\n\
typedef struct pb_istream_s pb_istream_t;\nint f(void);\n";

/// `PB_SET_ERROR` and `PB_RETURN_ERROR`, expanded as nanopb's `pb.h` spells
/// them: `(stream->errmsg = (stream)->errmsg ? (stream)->errmsg : (msg))`.
const ADMITTED_STORES: &[(&str, &str)] = &[
    (
        "set_error_statement",
        "void subject(pb_istream_t *stream) { (stream->errmsg = (stream)->errmsg ? (stream)->errmsg : (\"io error\")); }",
    ),
    (
        "self_or_literal_store",
        "void subject(pb_istream_t *stream) { stream->errmsg = stream->errmsg ? stream->errmsg : \"x\"; }",
    ),
    (
        "self_in_else_arm",
        "void subject(pb_istream_t *stream) { stream->errmsg = stream->errmsg ? \"x\" : stream->errmsg; }",
    ),
    (
        "self_or_null_void_place",
        "void subject(pb_istream_t *stream) { stream->state = stream->state ? stream->state : 0; }",
    ),
    // Deliberate pin update, card W45-SUB-OBJECT-STORE-VALUE-SHAPES: every
    // arm is a literal or a non-owning member read.
    (
        "another_objects_value_in_own_arm",
        "void subject(pb_istream_t *stream, pb_istream_t *t) { stream->buf = stream->buf ? t->buf : \"x\"; }",
    ),
    (
        "condition_not_the_place",
        "void subject(pb_istream_t *stream, int n) { stream->buf = n ? stream->buf : \"x\"; }",
    ),
    (
        "both_arms_own",
        "void subject(pb_istream_t *stream) { stream->buf = stream->buf ? stream->buf : stream->buf; }",
    ),
];

const ADMITTED_RETURNS: &[(&str, &str)] = &[
    (
        "return_error_int",
        "int subject(pb_istream_t *stream) { return (stream->errmsg = (stream)->errmsg ? (stream)->errmsg : (\"io error\")), 0; }",
    ),
    (
        "return_error_bool",
        "_Bool subject(pb_istream_t *stream) { return (stream->errmsg = (stream)->errmsg ? (stream)->errmsg : (\"io error\")), 0; }",
    ),
    (
        "return_error_guarded",
        "_Bool subject(pb_istream_t *stream, int n) { if (stream->n < n) return (stream->errmsg = (stream)->errmsg ? (stream)->errmsg : (\"end-of-stream\")), 0; stream->n -= n; return 1; }",
    ),
    (
        "return_string_store_negative_constant",
        "int subject(pb_istream_t *stream) { return (stream->errmsg = \"x\"), -1; }",
    ),
    // Deliberate pin update, card W45-SUB-OBJECT-STORE-VALUE-SHAPES.
    (
        "refused_store",
        "int subject(pb_istream_t *stream, pb_istream_t *t) { return (stream->buf = t->buf), 0; }",
    ),
];

/// A value that may add a reference: `Unknown`, the statement's refusal.
const REFUSED_STORES: &[(&str, &str)] = &[(
    "formal_pointer_other_arm",
    "void subject(pb_istream_t *stream, char *b) { stream->buf = stream->buf ? stream->buf : b; }",
)];

/// Another return shape: `Unknown`, the return's refusal.
const REFUSED_RETURNS: &[(&str, &str)] = &[
    (
        "pointer_result",
        "void *subject(pb_istream_t *stream) { return (stream->errmsg = \"x\"), (void *) 0; }",
    ),
    (
        "non_constant_value",
        "int subject(pb_istream_t *stream, int n) { return (stream->errmsg = \"x\"), n; }",
    ),
    (
        "two_stores",
        "int subject(pb_istream_t *stream) { return (stream->errmsg = \"x\"), (stream->buf = 0), 0; }",
    ),
];

/// A tracked or released owner: never `Safe`.
const NEVER_SAFE: &[(&str, &str)] = &[
    (
        "tracked_owner_store",
        "void subject(void) { pb_istream_t *o = q_alloc(); o->buf = o->buf ? o->buf : \"x\"; q_free(o); }",
    ),
    (
        "released_local_owner_return",
        "int subject(void) { pb_istream_t *stream = q_alloc(); q_free(stream); return (stream->errmsg = (stream)->errmsg ? (stream)->errmsg : (\"x\")), 0; }",
    ),
    (
        "released_formal_owner_return",
        "int subject(pb_istream_t *stream) { q_free(stream); return (stream->errmsg = (stream)->errmsg ? (stream)->errmsg : (\"x\")), 0; }",
    ),
    (
        "release_through_copied_value",
        "void subject(pb_istream_t *stream, pb_istream_t *t) { stream->buf = t->buf; q_free(t->buf); q_free(stream->buf); }",
    ),
    (
        "release_through_kept_value",
        "void subject(pb_istream_t *stream) { stream->buf = stream->buf ? stream->buf : \"x\"; q_free(stream->buf); }",
    ),
];

/// A statement and its comma form, decided alike.
const STATEMENT_AND_COMMA: &[(&str, &str, &str)] = &[
    (
        "retained_formal",
        "int subject(pb_istream_t *stream, char *b) { stream->buf = b; return 0; }",
        "int subject(pb_istream_t *stream, char *b) { return (stream->buf = b), 0; }",
    ),
    (
        "string_store",
        "int subject(pb_istream_t *stream) { stream->errmsg = \"x\"; return 0; }",
        "int subject(pb_istream_t *stream) { return (stream->errmsg = \"x\"), 0; }",
    ),
];

const SUMMARY: &str = "int fail(pb_istream_t *stream) { return (stream->errmsg = (stream)->errmsg ? (stream)->errmsg : (\"x\")), 0; }\n\
int subject(pb_istream_t *stream) { return fail(stream); }";

fn gs(source: &str) -> G {
    g(&format!("{S}{source}"))
}

fn gs_function(source: &str, function: &str) -> G {
    g_function(&format!("{S}{source}"), function)
}

// ---------------------------------------------------------------------------
// Admitted: the store, and the return comma around it
// ---------------------------------------------------------------------------

#[test]
fn the_self_or_literal_store_is_admitted() {
    if !clang_available() {
        return;
    }
    for (id, body) in ADMITTED_STORES {
        let run = gs(body);
        assert!(run.safe(), "{id}: {run:?}");
    }
}

#[test]
fn the_return_comma_is_the_store_then_the_constant() {
    if !clang_available() {
        return;
    }
    for (id, body) in ADMITTED_RETURNS {
        let run = gs(body);
        assert!(run.safe(), "{id}: {run:?}");
    }
}

/// The return is the statement then `return K;`: a store the statement
/// lowering decides is decided alike in the comma (rule 70's retention of a
/// formal into a formal's member, `Safe` as a statement, is `Safe` here too).
#[test]
fn the_comma_store_is_decided_as_its_statement() {
    if !clang_available() {
        return;
    }
    for (id, statement, comma) in STATEMENT_AND_COMMA {
        let (statement, comma) = (gs(statement), gs(comma));
        assert_eq!(
            statement.safe(),
            comma.safe(),
            "{id}: {statement:?} {comma:?}"
        );
        assert!(comma.safe(), "{id}: {comma:?}");
    }
}

// ---------------------------------------------------------------------------
// Refused: an identity, another condition, another return shape
// ---------------------------------------------------------------------------

#[test]
fn a_value_that_may_add_a_reference_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for (id, body) in REFUSED_STORES {
        let run = gs(body);
        assert!(run.unknown(), "{id}: {run:?}");
        assert!(run.refused(IND), "{id}: {run:?}");
    }
}

#[test]
fn another_return_comma_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for (id, body) in REFUSED_RETURNS {
        let run = gs(body);
        assert!(run.unknown(), "{id}: {run:?}");
        assert!(run.refused(RETURN), "{id}: {run:?}");
    }
}

#[test]
fn a_tracked_or_released_owner_is_never_safe() {
    if !clang_available() {
        return;
    }
    for (id, body) in NEVER_SAFE {
        let run = gs(body);
        assert!(!run.safe(), "{id}: {run:?}");
    }
}

#[test]
fn a_body_with_the_store_publishes_no_summary() {
    if !clang_available() {
        return;
    }
    let callee = gs_function(SUMMARY, "fail");
    assert!(callee.safe(), "{callee:?}");
    let caller = gs_function(SUMMARY, "subject");
    assert!(!caller.safe(), "{caller:?}");
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let sources_map = contract_sources();
    let source_pairs: Vec<(&str, &str)> = sources_map
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&source_pairs);
    let mut session = verdict_lock::VerdictLockSession::new("k3_self_or_literal_errmsg_store");
    let mut record_case = |id: &str, entry: &str, source: &str| {
        let full_source = format!("{DECLARATIONS}\n{S}{source}\n");
        let run = gs_function(source, entry);
        let verdict = match run.status {
            qcore_c_gateway::legacy_c::AnalysisStatus::Safe => "Safe",
            qcore_c_gateway::legacy_c::AnalysisStatus::Unsafe => "Unsafe",
            qcore_c_gateway::legacy_c::AnalysisStatus::Unknown => "Unknown",
            qcore_c_gateway::legacy_c::AnalysisStatus::Pending => "Pending",
        };
        session.record(
            id,
            entry,
            "clang_gap",
            &contracts_sha,
            &full_source,
            verdict,
            run.diagnostics,
        );
    };
    for table in [
        ADMITTED_STORES,
        ADMITTED_RETURNS,
        REFUSED_STORES,
        REFUSED_RETURNS,
        NEVER_SAFE,
    ] {
        for (id, body) in table {
            record_case(id, "subject", body);
        }
    }
    for (id, statement, comma) in STATEMENT_AND_COMMA {
        record_case(&format!("{id}_statement"), "subject", statement);
        record_case(&format!("{id}_comma"), "subject", comma);
    }
    record_case("summary_callee", "fail", SUMMARY);
    record_case("summary_caller", "subject", SUMMARY);
    assert_eq!(session.len(), 27);
    session.verify_or_emit(include_str!(
        "locks/k3_self_or_literal_errmsg_store.verdicts.lock"
    ));
}
