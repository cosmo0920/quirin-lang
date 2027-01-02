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

//! Card **MEMBER-PATH-STATES-THROUGH-INDIRECT-AND-EXTERNAL-CALLS** (Batch 80;
//! gateway rule 30, contract spec §C04.19.6): positive and negative controls
//! verifying that rule 30's body reading fails closed (keeps standing as a
//! declared assumption and refuses body-proof promotion) whenever an
//! unfollowed indirect, external, or non-`static` call may reach a stated
//! member path, while followed `static` helpers and non-reaching calls still
//! validate.
//!
//! Synthetic fixtures only (no production library facts). Types are spelled
//! LLP64-safely (`__SIZE_TYPE__` for `size_t`, no plain `long` at contract
//! positions, no `typedef enum`, no hosted `#include <stddef.h>`).

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::contract_dependencies::Recording;
use qcore_c_gateway::legacy_c::{C11TranslationUnit, ResourceContracts, analyze_unrestricted_c11};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe prelude: `__SIZE_TYPE__` matches `usize` on both LP64 and LLP64,
// no plain `long`, no `typedef enum`, no `#include <stddef.h>`.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ my_size_t;
struct item { int x; };
struct admin_req { struct item *args; };
struct op_s;
struct op_cbs {
    int (*parse)(struct op_s *op);
    int (*request)(struct item **args_slot);
    void (*partial_response)(struct op_s *fanout, const struct op_s *op);
};
struct op_u {
    struct admin_req admin;
    struct item *fanout_parent;
    struct item *other;
};
struct op_s {
    const struct op_cbs *cbs;
    struct op_s *fanout;
    struct op_u u;
};
void ext_list_move(struct item **dst, struct item **src);
void ext_observe(const struct op_s *op);
void ext_touch_item(struct item *it);
void ext_touch_slot(struct item **slot);
void ext_copy_bytes(void *dst, my_size_t n);
";

const RELEASED_CONTRACT: &str = "\
module contract;

extern fn worker(op: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(op);
    ensures normal resource_return_none();
    quant live #op: op_s.u.admin.args |-> #released;
};
";

const FANOUT_CONTRACT: &str = "\
module contract;

extern fn fanout_worker(op: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(op);
    ensures normal resource_return_none();
    quant live #op: op_s.u.fanout_parent |-> #released;
};
";

const STALE_CONTRACT: &str = "\
module contract;

extern fn stale_worker(op: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(op);
    ensures normal resource_return_none();
    quant live #op: op_s.u.admin.args |-> #stale;
};
";

fn load_contracts(text: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "member_path_indirect_external.qv".to_owned(),
        text.to_owned(),
    )]))
    .expect("synthetic member-path contract loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent MEMBER-PATH-STATES-THROUGH-INDIRECT-AND-EXTERNAL-CALLS \
                 test: {reason}"
            );
            false
        }
    }
}

struct BodyStanding {
    validated: BTreeSet<String>,
    withdrawn: BTreeSet<String>,
}

impl BodyStanding {
    fn promoted_rule_30(&self) -> bool {
        self.validated.contains("30")
    }

    fn stayed_assumption(&self) -> bool {
        !self.validated.contains("30") && !self.withdrawn.contains("30")
    }
}

/// Analyze a synthetic translation unit defining `declared` (and a trivial
/// `caller` entry point) and return rule 30's body-proof standing for
/// `declared`.
fn standing_of(declared: &str, body: &str, contracts: &ResourceContracts) -> BodyStanding {
    let text = format!(
        "{PRELUDE}\n{body}\n\
         void caller(struct op_s *op) {{ (void) op; }}\n"
    );
    let recording = Recording::start();
    let _outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "caller",
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let record = recording.finish();
    BodyStanding {
        validated: record.validated.get(declared).cloned().unwrap_or_default(),
        withdrawn: record.withdrawn.get(declared).cloned().unwrap_or_default(),
    }
}

// ---------------------------------------------------------------------------
// Positive controls: followed static helpers and non-reaching calls validate.
// ---------------------------------------------------------------------------

#[test]
fn static_helper_clearing_stated_path_promotes_rule_30() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(RELEASED_CONTRACT);
    let body = "\
static void clear_admin(struct admin_req *req) {
    req->args = (struct item *)((void *)0);
}
int worker(struct op_s *op) {
    clear_admin(&op->u.admin);
    return 0;
}
";
    let standing = standing_of("worker", body, &contracts);
    assert!(
        standing.promoted_rule_30(),
        "followed static helper clearing stated path must promote rule 30: validated={:?}, withdrawn={:?}",
        standing.validated,
        standing.withdrawn
    );
}

#[test]
fn external_call_on_member_value_or_disjoint_subobject_promotes_rule_30() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(RELEASED_CONTRACT);
    let body = "\
int worker(struct op_s *op) {
    op->u.admin.args = (struct item *)((void *)0);
    ext_touch_item(op->u.other);
    ext_touch_slot(&op->u.other);
    ext_copy_bytes((void *)0, (my_size_t)0);
    return 0;
}
";
    let standing = standing_of("worker", body, &contracts);
    assert!(
        standing.promoted_rule_30(),
        "external calls on member value or disjoint subobject must preserve rule 30 validation: validated={:?}, withdrawn={:?}",
        standing.validated,
        standing.withdrawn
    );
}

// ---------------------------------------------------------------------------
// Negative controls: indirect calls reaching stated paths fail closed.
// ---------------------------------------------------------------------------

#[test]
fn indirect_call_after_null_store_even_with_const_param_stays_assumption() {
    if !clang_available() {
        return;
    }
    // Mirrors `rd_kafka_admin_fanout_worker`: clears `fanout_parent` then
    // passes `op` to `cbs->partial_response` (whose parameter is `const`).
    let contracts = load_contracts(FANOUT_CONTRACT);
    let body = "\
int fanout_worker(struct op_s *op) {
    op->u.fanout_parent = (struct item *)((void *)0);
    op->cbs->partial_response(op->fanout, op);
    return 0;
}
";
    let standing = standing_of("fanout_worker", body, &contracts);
    assert!(
        standing.stayed_assumption(),
        "indirect call receiving formal after null store must stay declared assumption: validated={:?}, withdrawn={:?}",
        standing.validated,
        standing.withdrawn
    );
}

#[test]
fn indirect_call_receiving_stated_subobject_address_stays_assumption() {
    if !clang_available() {
        return;
    }
    // Mirrors `rd_kafka_admin_worker` passing `&rko->rko_u.admin_request.args`
    // to `cbs->request`.
    let contracts = load_contracts(RELEASED_CONTRACT);
    let body = "\
int worker(struct op_s *op) {
    op->u.admin.args = (struct item *)((void *)0);
    op->cbs->request(&op->u.admin.args);
    return 0;
}
";
    let standing = standing_of("worker", body, &contracts);
    assert!(
        standing.stayed_assumption(),
        "indirect call receiving address of stated path must stay declared assumption: validated={:?}, withdrawn={:?}",
        standing.validated,
        standing.withdrawn
    );
}

#[test]
fn indirect_call_inside_followed_static_helper_stays_assumption() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(RELEASED_CONTRACT);
    let body = "\
static int parse_response(struct op_s *o) {
    o->u.admin.args = (struct item *)((void *)0);
    return o->cbs->parse(o);
}
int worker(struct op_s *op) {
    return parse_response(op);
}
";
    let standing = standing_of("worker", body, &contracts);
    assert!(
        standing.stayed_assumption(),
        "indirect call inside static helper must stay declared assumption: validated={:?}, withdrawn={:?}",
        standing.validated,
        standing.withdrawn
    );
}

// ---------------------------------------------------------------------------
// Negative controls: external & non-static calls reaching stated paths fail closed.
// ---------------------------------------------------------------------------

#[test]
fn external_call_on_stated_subobject_inside_static_helper_stays_assumption() {
    if !clang_available() {
        return;
    }
    // Mirrors `rd_kafka_admin_worker` -> static helper -> external `rd_list_move`.
    let contracts = load_contracts(RELEASED_CONTRACT);
    let body = "\
static void move_args(struct op_s *o) {
    struct item *dst = (struct item *)((void *)0);
    ext_list_move(&dst, &o->u.admin.args);
}
int worker(struct op_s *op) {
    move_args(op);
    return 0;
}
";
    let standing = standing_of("worker", body, &contracts);
    assert!(
        standing.stayed_assumption(),
        "external call on stated subobject inside static helper must stay declared assumption: validated={:?}, withdrawn={:?}",
        standing.validated,
        standing.withdrawn
    );
}

#[test]
fn external_call_passing_formal_after_null_store_stays_assumption() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(RELEASED_CONTRACT);
    let body = "\
int worker(struct op_s *op) {
    op->u.admin.args = (struct item *)((void *)0);
    ext_observe(op);
    return 0;
}
";
    let standing = standing_of("worker", body, &contracts);
    assert!(
        standing.stayed_assumption(),
        "external call receiving formal after null store must stay declared assumption: validated={:?}, withdrawn={:?}",
        standing.validated,
        standing.withdrawn
    );
}

#[test]
fn nonstatic_unit_helper_is_not_followed_and_stays_assumption() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(RELEASED_CONTRACT);
    let body = "\
void nonstatic_clear(struct op_s *o) {
    o->u.admin.args = (struct item *)((void *)0);
}
int worker(struct op_s *op) {
    nonstatic_clear(op);
    return 0;
}
";
    let standing = standing_of("worker", body, &contracts);
    assert!(
        standing.stayed_assumption(),
        "non-static unit helper must not be followed and must stay declared assumption: validated={:?}, withdrawn={:?}",
        standing.validated,
        standing.withdrawn
    );
}

#[test]
fn indirect_or_external_call_before_null_test_on_stale_path_stays_assumption() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(STALE_CONTRACT);
    let indirect_body = "\
int stale_worker(struct op_s *op) {
    op->cbs->parse(op);
    if (!op->u.admin.args) {
        return 0;
    }
    return 0;
}
";
    let indirect = standing_of("stale_worker", indirect_body, &contracts);
    assert!(
        indirect.stayed_assumption(),
        "indirect call before null test on #stale path must stay declared assumption: validated={:?}, withdrawn={:?}",
        indirect.validated,
        indirect.withdrawn
    );

    let external_body = "\
int stale_worker(struct op_s *op) {
    ext_observe(op);
    if (!op->u.admin.args) {
        return 0;
    }
    return 0;
}
";
    let external = standing_of("stale_worker", external_body, &contracts);
    assert!(
        external.stayed_assumption(),
        "external call before null test on #stale path must stay declared assumption: validated={:?}, withdrawn={:?}",
        external.validated,
        external.withdrawn
    );
}
