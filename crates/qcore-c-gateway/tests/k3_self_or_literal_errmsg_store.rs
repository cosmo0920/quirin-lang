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

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::*;

/// nanopb's stream, as `pb.h` declares it (the callback and state members
/// spelled as plain pointers).
const S: &str = "struct pb_istream_s { const char *errmsg; void *state; char *buf; int n; };\n\
typedef struct pb_istream_s pb_istream_t;\nint f(void);\n";

/// `PB_SET_ERROR(stream, msg)` and `PB_RETURN_ERROR(stream, msg)`, expanded.
fn set_error(msg: &str) -> String {
    format!("(stream->errmsg = (stream)->errmsg ? (stream)->errmsg : ({msg}))")
}

fn return_error(msg: &str) -> String {
    format!("return {}, 0;", set_error(msg))
}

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
    for body in [
        format!("void subject(pb_istream_t *stream) {{ {}; }}", set_error("\"io error\"")),
        "void subject(pb_istream_t *stream) { stream->errmsg = stream->errmsg ? stream->errmsg : \"x\"; }".to_owned(),
        "void subject(pb_istream_t *stream) { stream->errmsg = stream->errmsg ? \"x\" : stream->errmsg; }".to_owned(),
        "void subject(pb_istream_t *stream) { stream->state = stream->state ? stream->state : 0; }".to_owned(),
    ] {
        let run = gs(&body);
        assert!(run.safe(), "{body}: {run:?}");
    }
}

#[test]
fn the_return_comma_is_the_store_then_the_constant() {
    if !clang_available() {
        return;
    }
    for body in [
        // nanopb's `PB_RETURN_ERROR` in an `int` and a `_Bool` function.
        format!(
            "int subject(pb_istream_t *stream) {{ {} }}",
            return_error("\"io error\"")
        ),
        format!(
            "_Bool subject(pb_istream_t *stream) {{ {} }}",
            return_error("\"io error\"")
        ),
        // Guarded, as nanopb's readers use it.
        format!(
            "_Bool subject(pb_istream_t *stream, int n) {{ if (stream->n < n) {} stream->n -= n; return 1; }}",
            return_error("\"end-of-stream\"")
        ),
        // Any rule-10v store and any integer constant.
        "int subject(pb_istream_t *stream) { return (stream->errmsg = \"x\"), -1; }".to_owned(),
    ] {
        let run = gs(&body);
        assert!(run.safe(), "{body}: {run:?}");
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
    for body in [
        // A formal's pointer in the other arm (example C).
        "void subject(pb_istream_t *stream, char *b) { stream->buf = stream->buf ? stream->buf : b; }",
        // Another object's value in the own arm.
        "void subject(pb_istream_t *stream, pb_istream_t *t) { stream->buf = stream->buf ? t->buf : \"x\"; }",
        // A condition that is not the place.
        "void subject(pb_istream_t *stream, int n) { stream->buf = n ? stream->buf : \"x\"; }",
        // Both arms the place's own value is no form of this card.
        "void subject(pb_istream_t *stream) { stream->buf = stream->buf ? stream->buf : stream->buf; }",
    ] {
        let run = gs(body);
        assert!(run.unknown(), "{body}: {run:?}");
        assert!(run.refused(IND), "{body}: {run:?}");
    }
}

#[test]
fn another_return_comma_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for body in [
        // A pointer result: the constant is no longer scalar custody-free.
        "void *subject(pb_istream_t *stream) { return (stream->errmsg = \"x\"), (void *) 0; }"
            .to_owned(),
        // A value that is not a constant.
        "int subject(pb_istream_t *stream, int n) { return (stream->errmsg = \"x\"), n; }"
            .to_owned(),
        // A store the statement lowering refuses: another object's pointer.
        "int subject(pb_istream_t *stream, pb_istream_t *t) { return (stream->buf = t->buf), 0; }"
            .to_owned(),
        // Two stores.
        "int subject(pb_istream_t *stream) { return (stream->errmsg = \"x\"), (stream->buf = 0), 0; }"
            .to_owned(),
    ] {
        let run = gs(&body);
        assert!(run.unknown(), "{body}: {run:?}");
        assert!(run.refused(RETURN), "{body}: {run:?}");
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
    for (statement, comma) in [
        (
            "int subject(pb_istream_t *stream, char *b) { stream->buf = b; return 0; }",
            "int subject(pb_istream_t *stream, char *b) { return (stream->buf = b), 0; }",
        ),
        (
            "int subject(pb_istream_t *stream) { stream->errmsg = \"x\"; return 0; }",
            "int subject(pb_istream_t *stream) { return (stream->errmsg = \"x\"), 0; }",
        ),
    ] {
        let (statement, comma) = (gs(statement), gs(comma));
        assert_eq!(statement.safe(), comma.safe(), "{statement:?} {comma:?}");
        assert!(comma.safe(), "{comma:?}");
    }
}

#[test]
fn a_tracked_or_released_owner_is_never_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        // A tracked owner may own its member.
        "void subject(void) { pb_istream_t *o = q_alloc(); o->buf = o->buf ? o->buf : \"x\"; q_free(o); }"
            .to_owned(),
        format!(
            "int subject(void) {{ pb_istream_t *stream = q_alloc(); q_free(stream); {} }}",
            return_error("\"x\"")
        ),
        // The owner released before the store.
        format!(
            "int subject(pb_istream_t *stream) {{ q_free(stream); {} }}",
            return_error("\"x\"")
        ),
        // A release through the kept value after the store.
        "void subject(pb_istream_t *stream) { stream->buf = stream->buf ? stream->buf : \"x\"; q_free(stream->buf); }"
            .to_owned(),
    ] {
        let run = gs(&body);
        assert!(!run.safe(), "{body}: {run:?}");
    }
}

#[test]
fn a_body_with_the_store_publishes_no_summary() {
    if !clang_available() {
        return;
    }
    let source = format!(
        "int fail(pb_istream_t *stream) {{ {} }}\n\
         int subject(pb_istream_t *stream) {{ return fail(stream); }}",
        return_error("\"x\"")
    );
    let callee = gs_function(&source, "fail");
    assert!(callee.safe(), "{callee:?}");
    let caller = gs_function(&source, "subject");
    assert!(!caller.safe(), "{caller:?}");
}
