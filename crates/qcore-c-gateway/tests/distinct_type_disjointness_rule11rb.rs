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

//! Card X1 (U17, Rule 11rb): End-to-end integration tests for C11 §6.5(7)
//! strict-aliasing distinct-struct-type disjointness wired into
//! `arg_provably_disjoint_from_guarded_base`.
//!
//! Covers:
//! 1. Distinct unrelated named `struct` pointers (`struct flb_a *`,
//!    `struct flb_b *`, including typedef aliases and pointer-to-struct members)
//!    discharge Rule 11rb across contracted calls;
//! 2. Fail-closed negative controls: `char *`, `unsigned char *`,
//!    `signed char *`, `void *`, `union *`, same struct type, directly embedded
//!    struct, transitively embedded struct, union-wrapped embedded struct,
//!    array-embedded struct, opaque/forward-declared struct, and C-style cast
//!    from `void *` to a distinct struct all stay `Unknown`.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, ResourceContracts, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
module contract;

extern fn touch_b(b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(b);
    ensures normal resource_return_none();
};

extern fn touch_a_and_b(a: ptr<mut, u8>, b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_field_unchanged(a, limit);
    ensures normal resource_return_none();
};

extern fn touch_char(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn touch_uchar(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn touch_schar(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn touch_void(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn touch_union(u: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(u);
    ensures normal resource_return_none();
};

extern fn touch_a(a: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_return_none();
};

extern fn touch_outer(o: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(o);
    ensures normal resource_return_none();
};

extern fn touch_top(t: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(t);
    ensures normal resource_return_none();
};

extern fn touch_holder(h: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(h);
    ensures normal resource_return_none();
};

extern fn touch_arr_outer(o: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(o);
    ensures normal resource_return_none();
};

extern fn touch_opaque(op: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(op);
    ensures normal resource_return_none();
};

extern fn consume(n: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "distinct_type_disjointness_rule11rb.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("distinct_type_disjointness_rule11rb fixture contracts load")
}

fn extract_observations(
    tag: &str,
    source: &str,
    contracts: &ResourceContracts,
) -> BTreeMap<String, Vec<String>> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let root: PathBuf = std::env::temp_dir().join(format!(
        "qcore-x1-distinct-type-{}-{}-{tag}",
        std::process::id(),
        id
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("create temp dir");
    let store = BinaryFragmentStore::new(&root, MAX_OBJECT_BYTES).expect("open store");
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        format!("{tag}.c"),
        "options",
        contracts,
    )
    .expect("extract prepared unit");
    let manifest = store
        .read_manifest(&receipt.manifest_id)
        .expect("read manifest");
    let _ = fs::remove_dir_all(&root);
    let mut out = BTreeMap::new();
    let mut rows = Vec::new();
    for leaf in manifest.functions {
        if leaf.source_observations.is_empty() {
            rows.push(format!("{}: clear", leaf.function));
        } else {
            for observation in &leaf.source_observations {
                rows.push(format!("{}: {}", leaf.function, observation.message));
            }
            out.insert(
                leaf.function,
                leaf.source_observations
                    .into_iter()
                    .map(|o| o.message)
                    .collect(),
            );
        }
    }
    let verdict = if out.is_empty() { "Safe" } else { "Unknown" };
    verdict_lock::record_running_case(source, verdict, rows);
    out
}

#[test]
fn distinct_unrelated_named_structs_discharge_rule_11rb() {
    if !clang_available() {
        return;
    }
    let source = r#"
struct flb_common {
    int id;
};
struct flb_b;
struct flb_a {
    int limit;
    struct flb_common common;
    struct flb_b *peer;
};
struct flb_b {
    int count;
    struct flb_common common;
};
typedef struct flb_a flb_a_t;
typedef struct flb_b flb_b_t;

int touch_b(struct flb_b *b);
int touch_a_and_b(struct flb_a *a, struct flb_b *b);
void consume(int n);

void distinct_struct_arg_only(struct flb_a *a, struct flb_b *b, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_b(b);
    if (a->limit > 0) {
        consume(val);
    }
}

void distinct_struct_alongside_guarded_base(struct flb_a *a, struct flb_b *b, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_a_and_b(a, b);
    if (a->limit > 0) {
        consume(val);
    }
}

void distinct_struct_typedef_aliases(flb_a_t *a, flb_b_t *b, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_b(b);
    if (a->limit > 0) {
        consume(val);
    }
}
"#;

    let obs = extract_observations("distinct_unrelated", source, &contracts());
    for func in [
        "distinct_struct_arg_only",
        "distinct_struct_alongside_guarded_base",
        "distinct_struct_typedef_aliases",
    ] {
        assert!(
            !obs.contains_key(func),
            "distinct unrelated struct pointers should discharge Rule 11rb in `{func}`; obs={obs:?}"
        );
    }
}

#[test]
fn char_void_union_same_and_embedded_structs_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    let source = r#"
struct flb_a {
    int limit;
};
struct flb_b {
    int count;
};
struct flb_outer {
    int flag;
    struct flb_a embedded;
};
struct flb_mid {
    struct flb_a leaf;
};
struct flb_top {
    struct flb_mid mid;
};
union flb_any {
    struct flb_a a;
    int raw;
};
struct flb_holder {
    union flb_any wrapped;
};
struct flb_arr_outer {
    struct flb_a items[2];
};
struct flb_opaque;

int touch_b(struct flb_b *b);
int touch_char(char *p);
int touch_uchar(unsigned char *p);
int touch_schar(signed char *p);
int touch_void(void *p);
int touch_union(union flb_any *u);
int touch_a(struct flb_a *a);
int touch_outer(struct flb_outer *o);
int touch_top(struct flb_top *t);
int touch_holder(struct flb_holder *h);
int touch_arr_outer(struct flb_arr_outer *o);
int touch_opaque(struct flb_opaque *op);
void consume(int n);

void ctrl_char_ptr_alias(struct flb_a *a, char *buf, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_char(buf);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_unsigned_char_ptr_alias(struct flb_a *a, unsigned char *buf, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_uchar(buf);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_signed_char_ptr_alias(struct flb_a *a, signed char *buf, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_schar(buf);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_void_ptr_alias(struct flb_a *a, void *p, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_void(p);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_union_ptr_alias(struct flb_a *a, union flb_any *u, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_union(u);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_same_struct_alias(struct flb_a *a, struct flb_a *other, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_a(other);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_direct_embedded_outer_arg(struct flb_a *a, struct flb_outer *o, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_outer(o);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_direct_embedded_inner_arg(struct flb_outer *o, struct flb_a *a, int n) {
    int val;
    if (o->flag > 0) {
        val = n;
    }
    touch_a(a);
    if (o->flag > 0) {
        consume(val);
    }
}

void ctrl_transitive_embedded_struct(struct flb_a *a, struct flb_top *t, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_top(t);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_embedded_via_union_member(struct flb_a *a, struct flb_holder *h, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_holder(h);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_embedded_array_of_struct(struct flb_a *a, struct flb_arr_outer *o, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_arr_outer(o);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_opaque_incomplete_struct(struct flb_a *a, struct flb_opaque *op, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_opaque(op);
    if (a->limit > 0) {
        consume(val);
    }
}

void ctrl_cast_void_to_distinct_struct(struct flb_a *a, void *raw, int n) {
    int val;
    if (a->limit > 0) {
        val = n;
    }
    touch_b((struct flb_b *)raw);
    if (a->limit > 0) {
        consume(val);
    }
}
"#;

    let obs = extract_observations("fail_closed_controls", source, &contracts());
    for func in [
        "ctrl_char_ptr_alias",
        "ctrl_unsigned_char_ptr_alias",
        "ctrl_signed_char_ptr_alias",
        "ctrl_void_ptr_alias",
        "ctrl_union_ptr_alias",
        "ctrl_same_struct_alias",
        "ctrl_direct_embedded_outer_arg",
        "ctrl_direct_embedded_inner_arg",
        "ctrl_transitive_embedded_struct",
        "ctrl_embedded_via_union_member",
        "ctrl_embedded_array_of_struct",
        "ctrl_opaque_incomplete_struct",
        "ctrl_cast_void_to_distinct_struct",
    ] {
        assert!(
            obs.contains_key(func),
            "fail-closed negative control `{func}` must stay Unknown; obs={obs:?}"
        );
    }
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/distinct_type_disjointness_rule11rb.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "distinct_type_disjointness_rule11rb.qv",
        CONTRACTS_QV,
    )]);
    let session = verdict_lock::replay_suite(
        "distinct_type_disjointness_rule11rb",
        "test",
        "distinct_type_disjointness_rule11rb",
        &contracts_sha,
        &[
            (
                "distinct_unrelated_named_structs_discharge_rule_11rb",
                distinct_unrelated_named_structs_discharge_rule_11rb as fn(),
            ),
            (
                "char_void_union_same_and_embedded_structs_stay_fail_closed",
                char_void_union_same_and_embedded_structs_stay_fail_closed as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!(
        "locks/distinct_type_disjointness_rule11rb.verdicts.lock"
    ));
}
