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

//! Card K3-POINTER-VALUED-STORES (round 34, gateway rule 10v amended):
//! pointer arithmetic over the destination's own object, end to end through
//! the custody gateway (route G).
//!
//! Every `Safe` here is `Safe` over the synthetic `q_*` fixture contracts and
//! promotes nothing; every `Safe` certificate is rechecked by the harness.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::*;

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> clang_gap::G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g_function(source: &str, function: &str) -> clang_gap::G {
    let run = clang_gap::g_function(source, function);
    verdict_lock::record_running_case(
        &format!(
            "// entry: {function}\n{}\n{source}\n",
            clang_gap::DECLARATIONS
        ),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

const S: &str = "struct S { char *name; char *end; void *state; struct S *self; \
char *slots[4]; int n; };\n\
struct E { char *base; long len; };\nstruct V { struct E *io; int n; };\nint f(void);\n";

fn gs(source: &str) -> G {
    g(&format!("{S}{source}"))
}

fn gs_function(source: &str, function: &str) -> G {
    g_function(&format!("{S}{source}"), function)
}

// ---------------------------------------------------------------------------
// Admitted: arithmetic over a pointer the destination's object already holds
// ---------------------------------------------------------------------------

#[test]
fn arithmetic_over_the_destinations_own_value_is_admitted() {
    if !clang_available() {
        return;
    }
    for body in [
        // nanopb's `buf_read`: the place advanced by its own value.
        "void subject(struct S *s, int n) { s->name = s->name + n; }",
        "void subject(struct S *s, int n) { s->state = (char *) s->state + n; }",
        "void subject(struct S *s, int n) { s->name = n + s->name; }",
        "void subject(struct S *s) { s->name = s->name - 1; }",
        // snappy's `writer_set_expected_length`: another member of the object.
        "void subject(struct S *s, int n) { s->end = s->name + n; }",
        "void subject(struct S *s, int i) { s->slots[i] = s->slots[i] + 1; }",
        // Monkey's `mk_iov_consume`: the same element through a pointer member.
        "void subject(struct V *v, int i, int n) { v->io[i].base = (char *) v->io[i].base + n; }",
        // A loop advancing the same place.
        "void subject(struct S *s, int n) { while (n-- > 0) s->name = s->name + 1; }",
    ] {
        let run = gs(body);
        assert!(run.safe(), "{body}: {run:?}");
    }
}

// ---------------------------------------------------------------------------
// Refused: a new reference, a stale copy, a tracked or released owner
// ---------------------------------------------------------------------------

#[test]
fn arithmetic_that_may_add_a_reference_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for body in [
        // Monkey's `request_set`: a formal's buffer (example C's missing
        // owner premise).
        "void subject(struct S *s, char *b, int n) { s->name = b + n; }",
        "void subject(struct S *s) { s->self->name = s->name + 1; }",
        // A local copy (nanopb's `buf_write`): the copy may be stale.
        "void subject(struct S *s, int n) { char *d = s->name; s->name = d + n; }",
        // An integer round trip.
        "void subject(struct S *s, int n) { s->name = (char *) ((long) s->name + n); }",
        // A call in the index.
        "void subject(struct S *s) { s->slots[f()] = s->slots[f()] + 1; }",
    ] {
        let run = gs(body);
        assert!(run.unknown(), "{body}: {run:?}");
        assert!(run.refused(IND), "{body}: {run:?}");
    }
}

/// Deliberate pin update, card W45-SUB-OBJECT-STORE-VALUE-SHAPES: a pointer
/// read from another untracked object, offset or not, is a non-owning value.
/// A release through either copy is never `Safe`.
#[test]
fn another_objects_pointer_is_a_non_owning_value() {
    if !clang_available() {
        return;
    }
    for body in [
        "void subject(struct S *s, struct S *t, int n) { s->name = t->name + n; }",
        "void subject(struct S *s) { s->end = s->self->name + 1; }",
    ] {
        let run = gs(body);
        assert!(run.safe(), "{body}: {run:?}");
    }
    for body in [
        "void subject(struct S *s) { s->self = 0; s->end = s->self->name + 1; }",
        "void subject(struct S *s, struct S *t, int n) { s->name = t->name + n; q_free(s->name); }",
        "void subject(struct S *s, struct S *t, int n) { q_free(t->name); s->name = t->name + n; }",
        "void subject(struct S *s, int n) { struct S *t = q_alloc(); q_free(t); s->name = t->name + n; }",
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{body}: {run:?}");
    }
}

#[test]
fn a_tracked_owner_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for body in [
        "void subject(void) { struct S *o = q_alloc(); o->name = o->name + 1; q_free(o); }",
        "struct S *subject(void) { struct S *o = q_alloc(); o->end = o->name + 1; return o; }",
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{body}: {run:?}");
        assert!(run.refused(IND), "{body}: {run:?}");
    }
}

#[test]
fn a_release_around_a_derived_store_is_never_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        // The owner released first.
        "void subject(struct S *s) { q_free(s); s->name = s->name + 1; }",
        // A release through the advanced place.
        "void subject(struct S *s) { s->name = s->name + 1; q_free(s->name); }",
        // A release through an alias of the place taken before the store.
        "void subject(struct S *s) { char **pp = &s->name; s->name = s->name + 1; q_free(*pp); }",
        // A release of the read value's object, then the derived store.
        "void subject(struct S *s) { q_free(s->name); s->end = s->name + 1; }",
    ] {
        let run = gs(body);
        assert!(!run.safe(), "{body}: {run:?}");
    }
}

#[test]
fn a_body_with_a_derived_store_publishes_no_summary() {
    if !clang_available() {
        return;
    }
    let source = "void advance(struct S *s, int n) { s->name = s->name + n; }\n\
                  void subject(struct S *s) { advance(s, 1); }";
    let callee = gs_function(source, "advance");
    assert!(callee.safe(), "{callee:?}");
    let caller = gs_function(source, "subject");
    assert!(!caller.safe(), "{caller:?}");
}

/// Every case above, replayed and pinned by
/// `locks/k3_pointer_valued_stores.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "k3_pointer_valued_stores",
        "per-case",
        "k3_pointer_valued_stores",
        &{
            let sources = clang_gap::contract_sources();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "arithmetic_over_the_destinations_own_value_is_admitted",
                arithmetic_over_the_destinations_own_value_is_admitted as fn(),
            ),
            (
                "arithmetic_that_may_add_a_reference_keeps_the_refusal",
                arithmetic_that_may_add_a_reference_keeps_the_refusal as fn(),
            ),
            (
                "another_objects_pointer_is_a_non_owning_value",
                another_objects_pointer_is_a_non_owning_value as fn(),
            ),
            (
                "a_tracked_owner_keeps_the_refusal",
                a_tracked_owner_keeps_the_refusal as fn(),
            ),
            (
                "a_release_around_a_derived_store_is_never_safe",
                a_release_around_a_derived_store_is_never_safe as fn(),
            ),
            (
                "a_body_with_a_derived_store_publishes_no_summary",
                a_body_with_a_derived_store_publishes_no_summary as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/k3_pointer_valued_stores.verdicts.lock"));
}
