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

//! Card SLOT-MOVE-AND-INTERIOR-BORROW (gateway rules 12x, 12y, 12z, 13a): the
//! brief's Rust controls on route G, over the synthetic `sm_*` surface
//! (`fixtures/contracts/slot_move_borrow.qv`). A `Safe` here is `Safe` over
//! those trusted test assumptions and promotes nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// Card FB-CHUNK-LIFECYCLE-CONTRACTS: the production `flb_input_name`
// declaration, a parent-borrowed result this rule checks in its defining unit.
#[path = "slot_move_interior_borrow/chunk_lifecycle_contracts.rs"]
mod chunk_lifecycle_contracts;

// Card W46-SDS-CAT-SAFE-IN-PLACE-REALLOC: the slot shapes of an in-place
// reallocation (rule 12x), synthetic and production.
#[path = "slot_move_interior_borrow/in_place_realloc.rs"]
mod in_place_realloc;

// Card SLOT-MOVE-SUMMARY-INFERENCE: a helper forwarding its slot formal to
// slot movers (rule 12x amended).
#[path = "slot_move_interior_borrow/slot_move_summary.rs"]
mod slot_move_summary;
// Card FLB-SDS-REALLOC-CONTRACTS: the production `flb_sds` declarations
// against Fluent Bit's call shapes (rule 12x and the reallocated result).
#[path = "slot_move_interior_borrow/flb_sds_contracts.rs"]
mod flb_sds_contracts;
// Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: the slot pointee result and the
// borrowed tail beside a slot move, over the production modules.
#[path = "slot_move_interior_borrow/slot_move_forms.rs"]
mod slot_move_forms;
// Card SLOT-POINTEE-RESULT-STORED-BACK: a slot pointee result stored back
// into its own slot (rule 12x amended).
#[path = "slot_move_interior_borrow/slot_pointee_stored_back.rs"]
mod slot_pointee_stored_back;
// Card DERIVED-BASE-CAST-READING (rule 12y amended): a borrowed result over
// a member address.
#[path = "slot_move_interior_borrow/derived_base_reading.rs"]
mod derived_base_reading;
// Card BORROW-CREATED-INSERTED-CHILD (rule 13a amended): a fetched or
// created-and-inserted child as a validated borrowed result, over the
// production CMetrics and CFL declarations.
#[path = "slot_move_interior_borrow/external_metadata_kvlist.rs"]
mod external_metadata_kvlist;
// Card R134-5 (rule 117): in-out reallocated buffer slots.
#[path = "slot_move_interior_borrow/inout_realloc_slot.rs"]
mod inout_realloc_slot;

const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
void *sm_alloc(size_t n); void sm_free(void *p); size_t sm_len(const char *s);
void sm_touch(void *p);
void sm_cat(char **slot, const char *text);
void sm_grow(char **slot, size_t n);
void *sm_child(void *parent, const char *key);
void *sm_private(void *parent);
size_t sm_reader(void *slice, char **out);
__INT64_TYPE__ sm_strtol(const char *nptr, char **end, int base);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "slot_move_borrow.qcore".to_owned(),
        include_str!("fixtures/contracts/slot_move_borrow.qv").to_owned(),
    )]))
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
            eprintln!("skipping Clang-dependent SLOT-MOVE-AND-INTERIOR-BORROW test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    kinds: Vec<String>,
}

impl Row {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
    /// Not `Safe`, and no violation candidate: a refusal, never an accusation.
    fn refused(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }
    fn mentions(&self, key: &str) -> bool {
        self.kinds.iter().any(|kind| kind.contains(key))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

/// Every row of the unit `PRELUDE + source`, keyed by function.
fn rows(source: &str) -> BTreeMap<String, Row> {
    let text = format!("{PRELUDE}\n{source}\n");
    let entry = source
        .split('(')
        .next()
        .and_then(|head| head.split_whitespace().last())
        .expect("a definition")
        .trim_start_matches('*')
        .to_owned();
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        &entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    summary
        .functions
        .iter()
        .map(|(name, row)| {
            (
                name.clone(),
                Row {
                    status: row.status,
                    kinds: row
                        .diagnostics
                        .iter()
                        .map(|d| match &d.kind {
                            LegacyDiagnosticKind::Unsupported { description } => {
                                description.clone()
                            }
                            other => format!("{other:?}"),
                        })
                        .collect(),
                },
            )
        })
        .collect()
}

fn one(source: &str, name: &str) -> Row {
    let mut rows = rows(source);
    rows.remove(name)
        .unwrap_or_else(|| panic!("no row `{name}` in {rows:?}"))
}

// ---------------------------------------------------------------------------
// Class 2: slot move (rule 12x)
// ---------------------------------------------------------------------------

#[test]
fn the_slot_keeps_exactly_one_object_across_a_move() {
    if !clang_available() {
        return;
    }
    // One release of the slot discharges it: the slot always owns one object.
    let row = one(
        "void f(void) { char *b = sm_alloc(8); sm_cat(&b, \"x\"); sm_len(b); sm_free(b); }",
        "f",
    );
    assert!(row.safe(), "{row:?}");
    // The failure arm: the original stays in the slot, so it is still owed.
    let row = one(
        "void f(void) { char *b = sm_alloc(8); sm_cat(&b, \"x\"); }",
        "f",
    );
    assert!(!row.safe() && row.mentions("Leak"), "{row:?}");
}

#[test]
fn a_use_of_the_old_alias_after_a_slot_move_is_refused() {
    if !clang_available() {
        return;
    }
    let row = one(
        "void f(void) { char *b = sm_alloc(8); char *old = b; sm_cat(&b, \"x\"); \
         sm_len(old); sm_free(b); }",
        "f",
    );
    assert!(row.refused() && row.mentions("slot-move-alias"), "{row:?}");
    // A release through the old alias is refused, never a release.
    let row = one(
        "void f(void) { char *b = sm_alloc(8); char *old = b; sm_cat(&b, \"x\"); \
         sm_free(old); sm_free(b); }",
        "f",
    );
    assert!(row.refused(), "{row:?}");
    assert!(!row.mentions("DoubleRelease"), "{row:?}");
}

#[test]
fn a_caller_slot_passed_through_is_safe_and_anything_else_is_undecided() {
    if !clang_available() {
        return;
    }
    let row = one(
        "void g(char **buf) { sm_cat(buf, \"x\"); sm_cat(buf, \"y\"); }",
        "g",
    );
    assert!(row.safe(), "{row:?}");
    // The body reads the slot's object: it holds an alias the move invalidates.
    let row = one(
        "void g(char **buf) { char *p = *buf; sm_cat(buf, \"x\"); sm_len(p); }",
        "g",
    );
    assert!(!row.safe(), "{row:?}");
    // A slot holding no tracked identity: undecided.
    let row = one("void g(char *s) { sm_cat(&s, \"x\"); }", "g");
    assert!(
        row.refused() && row.mentions("slot-move-undecided"),
        "{row:?}"
    );
}

// ---------------------------------------------------------------------------
// Class 8: interior borrow (rule 12y)
// ---------------------------------------------------------------------------

#[test]
fn an_interior_use_after_the_parent_release_is_refused() {
    if !clang_available() {
        return;
    }
    let row = one(
        "void f(void) { char *p = sm_alloc(8); char *c = sm_private(p); sm_free(p); sm_len(c); }",
        "f",
    );
    assert!(
        row.refused() && row.mentions("interior-borrow-ended"),
        "{row:?}"
    );
}

#[test]
fn an_interior_use_after_an_invalidating_mutation_is_refused() {
    if !clang_available() {
        return;
    }
    let row = one(
        "void f(void *p) { char *c = sm_private(p); sm_touch(p); sm_len(c); }",
        "f",
    );
    assert!(
        row.refused() && row.mentions("interior-borrow-ended"),
        "{row:?}"
    );
    // A write through one borrow ends its sibling.
    let row = one(
        "void f(void *p) { char *a = sm_private(p); char *b = sm_child(p, \"k\"); \
         if (b) { sm_touch(b); sm_len(a); } }",
        "f",
    );
    assert!(row.refused(), "{row:?}");
}

#[test]
fn a_release_of_an_interior_pointer_is_refused() {
    if !clang_available() {
        return;
    }
    let row = one(
        "void f(void *p) { char *c = sm_private(p); sm_free(c); }",
        "f",
    );
    assert!(row.refused(), "{row:?}");
    assert!(!row.mentions("InvalidRelease"), "{row:?}");
    let row = one(
        "void f(void) { char *p = sm_alloc(8); char *c = sm_private(p); sm_free(c); sm_free(p); }",
        "f",
    );
    assert!(row.refused(), "{row:?}");
}

#[test]
fn a_lazily_created_child_is_owned_by_the_parent() {
    if !clang_available() {
        return;
    }
    // No obligation for the caller; a write through it reaches the parent.
    let row = one(
        "void f(void *p) { char *c = sm_private(p); sm_touch(c); sm_len(c); *c = 0; }",
        "f",
    );
    assert!(row.safe(), "{row:?}");
    let row = one(
        "void f(void) { char *p = sm_alloc(8); char *c = sm_private(p); sm_len(c); sm_free(p); }",
        "f",
    );
    assert!(row.safe(), "{row:?}");
}

#[test]
fn a_forwarded_borrow_keeps_its_ending_rules() {
    if !clang_available() {
        return;
    }
    let rows = rows(
        "void *w(void *p) { return sm_private(p); }\n\
         void *wc(const void *p) { return sm_private((void *)p); }\n\
         void x(void *p) { char *c = w(p); sm_len(c); }\n\
         void y(void *p) { char *c = w(p); sm_touch(p); sm_len(c); }",
    );
    assert!(rows["w"].safe(), "{:?}", rows["w"]);
    assert!(rows["wc"].safe(), "{:?}", rows["wc"]);
    assert!(rows["x"].safe(), "{:?}", rows["x"]);
    assert!(rows["y"].refused(), "{:?}", rows["y"]);
}

// ---------------------------------------------------------------------------
// The derived out slot (rule 12z)
// ---------------------------------------------------------------------------

#[test]
fn a_derived_out_slot_owns_nothing() {
    if !clang_available() {
        return;
    }
    let row = one(
        "size_t f(void *slice) { char *q; size_t n = sm_reader(slice, &q); return n; }",
        "f",
    );
    assert!(row.safe(), "{row:?}");
    // Its value released: refused.
    let row = one(
        "void f(void *slice) { char *q; sm_reader(slice, &q); sm_free(q); }",
        "f",
    );
    assert!(row.refused(), "{row:?}");
    // The slot would overwrite a tracked identity: refused.
    let row = one(
        "void f(void *slice) { char *q = sm_alloc(1); sm_reader(slice, &q); sm_free(q); }",
        "f",
    );
    assert!(
        row.refused() && row.mentions("out-derived-undecided"),
        "{row:?}"
    );
    // A caller's slot passed through, and a NULL slot under `nullable`.
    let rows = rows(
        "size_t r(void *slice, char **p) { return sm_reader(slice, p); }\n\
         __INT64_TYPE__ s(const char *text) { return sm_strtol(text, 0, 10); }\n\
         __INT64_TYPE__ t(const char *text) { char *end; __INT64_TYPE__ v = sm_strtol(text, &end, 10); return v; }",
    );
    assert!(rows["r"].safe(), "{:?}", rows["r"]);
    assert!(rows["s"].safe(), "{:?}", rows["s"]);
    assert!(rows["t"].safe(), "{:?}", rows["t"]);
}

// ---------------------------------------------------------------------------
// Body checks (rule 13a)
// ---------------------------------------------------------------------------

#[test]
fn a_declaration_its_own_body_does_not_validate_is_withdrawn_in_that_unit() {
    if !clang_available() {
        return;
    }
    // A slot-moving body that forwards its slot validates; one that stores
    // into the slot does not, and its callers then see an uncontracted callee.
    let rows = rows(
        "void sm_cat(char **slot, const char *text) { *slot = 0; sm_len(text); }\n\
         void caller(void) { char *b = sm_alloc(8); sm_cat(&b, \"x\"); sm_free(b); }",
    );
    assert!(
        rows["caller"].mentions("call to uncontracted function `sm_cat`"),
        "{:?}",
        rows["caller"]
    );
    let rows = rows_of_borrowed_bodies();
    assert!(
        rows.0.safe(),
        "a child reached from the parent: {:?}",
        rows.0
    );
    // The withdrawn declaration no longer governs: the body's own summary
    // (a fresh owned object) does, and the caller that drops it leaks.
    assert!(
        !rows.1.safe() && rows.1.mentions("Leak"),
        "a fresh object returned as a borrow: {:?}",
        rows.1
    );
}

fn rows_of_borrowed_bodies() -> (Row, Row) {
    let good = one(
        "struct node { struct node *child; struct node *next; void *priv; };\n\
         void *sm_private(void *parent) { struct node *n = parent; void *p; \
         if (!(p = n->priv)) { p = sm_alloc(4); n->priv = p; } return p; }\n\
         void caller(void *parent) { char *c = sm_private(parent); sm_len(c); }",
        "caller",
    );
    let bad = one(
        "void *sm_private(void *parent) { void *p = sm_alloc(4); sm_len(parent); return p; }\n\
         void caller(void *parent) { char *c = sm_private(parent); sm_len(c); }",
        "caller",
    );
    (good, bad)
}

// ---------------------------------------------------------------------------
// Card INTERIOR-BORROW-READS-ALIAS-PEERS: may-alias peers are not read operands
// ---------------------------------------------------------------------------

#[test]
fn reading_a_may_alias_peer_of_an_ended_borrow_is_not_a_use_of_the_ended_borrow() {
    if !clang_available() {
        return;
    }
    // Typedef'd record pointer (the MAY-ALIAS-TYPEDEF-RECORD / librdkafka
    // shape): `prev` is a borrowed `Topic *` whose parent is mutated, ending
    // `prev`. Reading `topic->err` has `prev` as a may-alias peer in
    // `alias_reads`, but does not read `prev`.
    let typedef_peer = one(
        "typedef struct topic { int err; } Topic;\n\
         int f(void *parent, Topic *topic) {\n\
             Topic *prev = (Topic *) sm_private(parent);\n\
             sm_touch(parent);\n\
             return topic->err;\n\
         }",
        "f",
    );
    assert!(
        !typedef_peer.mentions("interior-borrow-ended"),
        "reading `topic->err` must not accuse ended borrow `prev`: {typedef_peer:?}"
    );
    assert!(typedef_peer.safe(), "{typedef_peer:?}");

    // Same with a plain tagged `struct topic_rec *`, plus a scalar member store
    // through `topic->err = 1;` that also carries `prev` as an alias peer.
    let struct_peer = one(
        "struct topic_rec { int err; };\n\
         int f(void *parent, struct topic_rec *topic) {\n\
             struct topic_rec *prev = (struct topic_rec *) sm_private(parent);\n\
             int e;\n\
             sm_touch(parent);\n\
             topic->err = 1;\n\
             e = topic->err;\n\
             return e;\n\
         }",
        "f",
    );
    assert!(
        !struct_peer.mentions("interior-borrow-ended"),
        "reading/writing `topic->err` must not accuse ended borrow `prev`: {struct_peer:?}"
    );
    assert!(struct_peer.safe(), "{struct_peer:?}");

    // Soundness control: a real read of the ended borrow `prev` itself MUST
    // still be refused with `interior-borrow-ended` (member read, member store,
    // and call argument).
    let real_read = one(
        "typedef struct topic { int err; } Topic;\n\
         int f(void *parent, Topic *topic) {\n\
             Topic *prev = (Topic *) sm_private(parent);\n\
             int e;\n\
             sm_touch(parent);\n\
             e = prev->err;\n\
             return e + topic->err;\n\
         }",
        "f",
    );
    assert!(
        real_read.refused() && real_read.mentions("interior-borrow-ended"),
        "real read `prev->err` must still be refused: {real_read:?}"
    );

    let real_store = one(
        "typedef struct topic { int err; } Topic;\n\
         int f(void *parent, Topic *topic) {\n\
             Topic *prev = (Topic *) sm_private(parent);\n\
             sm_touch(parent);\n\
             prev->err = 1;\n\
             return topic->err;\n\
         }",
        "f",
    );
    assert!(
        real_store.refused() && real_store.mentions("interior-borrow-ended"),
        "real store `prev->err = 1` must still be refused: {real_store:?}"
    );

    let real_call = one(
        "typedef struct topic { int err; } Topic;\n\
         size_t f(void *parent, Topic *topic) {\n\
             Topic *prev = (Topic *) sm_private(parent);\n\
             sm_touch(parent);\n\
             (void) topic->err;\n\
             return sm_len((const char *) prev);\n\
         }",
        "f",
    );
    assert!(
        real_call.refused() && real_call.mentions("interior-borrow-ended"),
        "real call reading `prev` must still be refused: {real_call:?}"
    );
}

// ---------------------------------------------------------------------------
// Card BORROW-NESTED-CHILD-CALL: nested borrowed-result calls and whole-call
// returns of borrowed results (rule 12y)
// ---------------------------------------------------------------------------

#[test]
fn a_nested_borrowed_child_call_keeps_parent_borrow_and_ends_siblings() {
    if !clang_available() {
        return;
    }
    // Positive: nested borrow chain with literal keys keeps ancestors valid
    // until the owned root is released last.
    let nested_ok = one(
        "void f(void) {\n\
             char *root = sm_alloc(8);\n\
             char *a = sm_child(root, \"a\");\n\
             char *b = sm_child(a, \"b\");\n\
             char *c = sm_child(b, \"c\");\n\
             sm_len(c);\n\
             sm_len(b);\n\
             sm_len(a);\n\
             sm_free(root);\n\
         }",
        "f",
    );
    assert!(nested_ok.safe(), "{nested_ok:?}");

    // Negative: a second nested child on the same parent borrow ends the
    // earlier child sibling (C04.3.4 rule 3).
    let sibling_ended = one(
        "void f(void *root) {\n\
             char *a = sm_child(root, \"a\");\n\
             char *b1 = sm_child(a, \"b1\");\n\
             char *b2 = sm_child(a, \"b2\");\n\
             sm_len(b2);\n\
             sm_len(b1);\n\
         }",
        "f",
    );
    assert!(
        sibling_ended.refused() && sibling_ended.mentions("interior-borrow-ended"),
        "earlier child sibling must be ended: {sibling_ended:?}"
    );

    // Negative: releasing the owning root ends nested child borrows.
    let after_root_free = one(
        "void f(void) {\n\
             char *root = sm_alloc(8);\n\
             char *a = sm_child(root, \"a\");\n\
             char *b = sm_child(a, \"b\");\n\
             sm_free(root);\n\
             sm_len(b);\n\
         }",
        "f",
    );
    assert!(
        after_root_free.refused() && after_root_free.mentions("interior-borrow-ended"),
        "use of nested child after root release must be refused: {after_root_free:?}"
    );

    // Negative: releasing a nested borrowed child is refused (never Safe,
    // never accused as InvalidRelease).
    let free_nested = one(
        "void f(void) {\n\
             char *root = sm_alloc(8);\n\
             char *a = sm_child(root, \"a\");\n\
             char *b = sm_child(a, \"b\");\n\
             sm_free(b);\n\
             sm_free(root);\n\
         }",
        "f",
    );
    assert!(free_nested.refused(), "{free_nested:?}");
    assert!(!free_nested.mentions("InvalidRelease"), "{free_nested:?}");

    // Negative: rebinding the owning root transitively ends nested child
    // borrows.
    let rebound_root = one(
        "void f(void *root, void *other) {\n\
             char *a = sm_child(root, \"a\");\n\
             char *b = sm_child(a, \"b\");\n\
             root = other;\n\
             sm_len(b);\n\
         }",
        "f",
    );
    assert!(
        rebound_root.refused() && rebound_root.mentions("interior-borrow-ended"),
        "rebinding root must end nested child borrow: {rebound_root:?}"
    );

    // Fail-closed: a non-scalar pointer argument beside the parent borrow
    // still ends the parent borrow while the newly returned child stays valid
    // until root release.
    let non_scalar_arg_ends_parent = one(
        "void f(void *root, const char *k) {\n\
             char *a = sm_child(root, \"a\");\n\
             char *b = sm_child(a, k);\n\
             sm_len(b);\n\
             sm_len(a);\n\
         }",
        "f",
    );
    assert!(
        non_scalar_arg_ends_parent.refused()
            && non_scalar_arg_ends_parent.mentions("interior-borrow-ended"),
        "non-scalar co-argument must still end parent borrow `a`: {non_scalar_arg_ends_parent:?}"
    );
}

#[test]
fn a_whole_call_return_of_a_nested_borrowed_result_forwards_borrowed_extent() {
    if !clang_available() {
        return;
    }
    let suite = rows(
        "void *deep(void *root, const char *k) {\n\
             void *a = sm_child(root, \"a\");\n\
             if (!a) { return 0; }\n\
             void *b = sm_child(a, \"b\");\n\
             if (!b) { return 0; }\n\
             return sm_child(b, k);\n\
         }\n\
         void ok_caller(void) {\n\
             char *root = sm_alloc(8);\n\
             char *leaf = deep(root, \"c\");\n\
             if (leaf) { sm_len(leaf); }\n\
             sm_free(root);\n\
         }\n\
         void uaf_caller(void) {\n\
             char *root = sm_alloc(8);\n\
             char *leaf = deep(root, \"c\");\n\
             sm_free(root);\n\
             if (leaf) { sm_len(leaf); }\n\
         }\n\
         void free_child_caller(void) {\n\
             char *root = sm_alloc(8);\n\
             char *leaf = deep(root, \"c\");\n\
             if (leaf) { sm_free(leaf); }\n\
             sm_free(root);\n\
         }",
    );
    assert!(suite["deep"].safe(), "{:?}", suite["deep"]);
    assert!(suite["ok_caller"].safe(), "{:?}", suite["ok_caller"]);
    assert!(
        suite["uaf_caller"].refused() && suite["uaf_caller"].mentions("interior-borrow-ended"),
        "use after root release through wrapper must be refused: {:?}",
        suite["uaf_caller"]
    );
    assert!(
        suite["free_child_caller"].refused(),
        "releasing borrowed child from wrapper must be refused: {:?}",
        suite["free_child_caller"]
    );

    // Negative: returning a borrowed child of a local owned root (not a
    // formal) must never be Safe.
    let local_root = one(
        "void *bad_local(const char *k) {\n\
             char *root = sm_alloc(8);\n\
             char *a = sm_child(root, \"a\");\n\
             return sm_child(a, k);\n\
         }",
        "bad_local",
    );
    assert!(!local_root.safe(), "{local_root:?}");

    // Negative: returning a borrowed child after releasing the formal root
    // must never be Safe.
    let uaf_return = one(
        "void *bad_uaf(void *root, const char *k) {\n\
             char *a = sm_child(root, \"a\");\n\
             sm_free(root);\n\
             return sm_child(a, k);\n\
         }",
        "bad_uaf",
    );
    assert!(!uaf_return.safe(), "{uaf_return:?}");
}

#[test]
fn borrow_trace_vectors_including_nested_children_hold() {
    use qcore_c_gateway::slot_move_borrow::{BORROW_TRACE_VECTORS, borrow_replay};

    assert_eq!(BORROW_TRACE_VECTORS.len(), 14);
    for (path, refused) in BORROW_TRACE_VECTORS {
        let state = borrow_replay(path);
        assert_eq!(state.refused, refused, "{path:?}");
        assert!(state.owed.is_empty(), "a borrow is never owed: {path:?}");
    }
}
