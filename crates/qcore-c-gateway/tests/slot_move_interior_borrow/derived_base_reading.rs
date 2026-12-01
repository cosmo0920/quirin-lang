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

//! Card DERIVED-BASE-CAST-READING (gateway rule 12y amended): a borrowed
//! result over a member address `&P->m` is borrowed from `P`'s object, with
//! rule 12y's ending rules, on route G over the synthetic `sm_*` surface. A
//! module of `slot_move_interior_borrow.rs`, so the suite gains no test
//! target (GATE-SCOPE-READ-CENSUS-FLOOR). A `Safe` here is over the fixture's
//! trusted test assumptions and promotes nothing.

use super::{clang_available, one};

const HOLDER: &str = "struct sm_list { void *next; void *prev; }; \
struct sm_holder { int n; void *head; struct sm_list list; struct sm_list lists[2]; };";

fn unit(body: &str) -> String {
    format!("{HOLDER}\n{body}")
}

#[test]
fn a_borrow_over_a_member_address_of_a_formal_is_admitted() {
    if !clang_available() {
        return;
    }
    let row = one(
        &unit(
            "void f(struct sm_holder *h) { char *c = sm_child(&h->list, \"k\"); \
             if (c) { sm_len(c); } }",
        ),
        "f",
    );
    assert!(row.safe(), "{row:?}");
}

#[test]
fn a_borrow_over_a_member_address_of_a_tracked_object_ends_at_its_release() {
    if !clang_available() {
        return;
    }
    let row = one(
        &unit(
            "void f(void) { struct sm_holder *h = sm_alloc(sizeof *h); \
             char *c = sm_private(&h->list); sm_len(c); sm_free(h); }",
        ),
        "f",
    );
    assert!(row.safe(), "{row:?}");
    let row = one(
        &unit(
            "void f(void) { struct sm_holder *h = sm_alloc(sizeof *h); \
             char *c = sm_private(&h->list); sm_free(h); sm_len(c); }",
        ),
        "f",
    );
    assert!(
        row.refused() && row.mentions("interior-borrow-ended"),
        "{row:?}"
    );
}

#[test]
fn a_write_to_the_object_or_the_member_ends_the_borrow() {
    if !clang_available() {
        return;
    }
    for (label, write) in [
        ("a store to the member", "h->list.next = 0;"),
        ("a store to another member of the object", "h->head = 0;"),
        ("a call that may write the object", "sm_touch(h);"),
        ("a call that may write the member", "sm_touch(&h->list);"),
        ("a rebinding of the pointer", "h = 0;"),
    ] {
        let row = one(
            &unit(&format!(
                "void f(struct sm_holder *h) {{ char *c = sm_private(&h->list); {write} \
                 sm_len(c); }}"
            )),
            "f",
        );
        assert!(!row.safe(), "{label}: {row:?}");
        assert!(row.refused(), "{label}: {row:?}");
    }
}

#[test]
fn a_member_address_the_reader_does_not_resolve_keeps_the_refusal() {
    if !clang_available() {
        return;
    }
    for (label, base) in [
        ("a variable subscript after the member", "&h->lists[i]"),
        ("a variable subscript before the arrow", "&hs[i]->list"),
        ("a dereference before the arrow", "&(*hs)->list"),
    ] {
        let row = one(
            &unit(&format!(
                "void f(struct sm_holder *h, struct sm_holder **hs, int i) {{ \
                 char *c = sm_child({base}, \"k\"); if (c) {{ sm_len(c); }} }}"
            )),
            "f",
        );
        assert!(!row.safe(), "{label}: {row:?}");
    }
}
