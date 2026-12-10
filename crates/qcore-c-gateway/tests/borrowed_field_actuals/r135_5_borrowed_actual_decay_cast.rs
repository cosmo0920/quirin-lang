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

//! Card **R135-5** (gateway rule 121): positive and negative regression
//! fixtures for fixed-size scalar array-member decay on bound-untracked roots,
//! scalar-typed casts of admitted scalar member chains, constant-index scalar
//! array element members, and `(void *)&scalar_local` / `(const void *)&scalar_local`
//! at `Borrowed` and `resource_variadic_data_tail()` actuals.
//!
//! Uses `__SIZE_TYPE__` and `unsigned long long` / `long long` (LLP64-safe).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ResourceContracts, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const R135_5_CONTRACTS: &str = r#"
module contract;
    extern fn r_alloc() -> ptr<mut, u8>
    contract {
        requires resource_contract_v1;
        ensures normal resource_return_owned(nullable);
    };

    extern fn r_free(p: ptr<mut, u8>) -> unit
    contract {
        requires resource_contract_v1;
        ensures normal resource_released(p, nullable);
        ensures normal resource_return_none();
    };

    extern fn r_out(slot: ptr<mut, ptr<mut, u8>>) -> i32
    contract {
        requires resource_contract_v1;
        ensures normal resource_out(slot, nullable);
        ensures normal resource_return_none();
    };

    extern fn r_close_fd(fd: i32) -> i32
    contract {
        requires resource_contract_v1;
        ensures normal resource_released(fd, valid);
        ensures normal resource_kind(fd, descriptor);
        ensures normal resource_return_none();
    };

    extern fn r_strcmp(a: ptr<const, u8>, b: ptr<const, u8>) -> i32
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(a);
        ensures normal resource_borrowed(b);
        ensures normal resource_return_none();
    };

    extern fn r_log(level: i32, fmt: ptr<const, u8>) -> i32
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(level);
        ensures normal resource_borrowed(fmt);
        ensures normal resource_variadic_data_tail();
        ensures normal resource_return_none();
    };

    extern fn r_snprintf(buf: ptr<mut, u8>, size: usize, fmt: ptr<const, u8>) -> i32
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(buf);
        ensures normal resource_borrowed(size);
        ensures normal resource_borrowed(fmt);
        ensures normal resource_variadic_borrowed_tail();
        ensures normal resource_return_none();
    };

    extern fn r_write(fd: i32, buf: ptr<const, u8>, n: usize) -> isize
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(fd);
        ensures normal resource_borrowed(buf);
        ensures normal resource_borrowed(n);
        ensures normal resource_return_none();
    };

    extern fn r_chunk_name(ic: ptr<mut, u8>) -> ptr<const, u8>
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(ic);
        ensures normal resource_return_none();
    };

    extern fn r_getpid() -> i32
    contract {
        requires resource_contract_v1;
        ensures normal resource_return_none();
    };

    extern fn r_time_get(tm: ptr<mut, u8>) -> i32
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(tm);
        ensures normal resource_return_none();
    };

    extern fn r_get_item(cfg: ptr<mut, u8>) -> ptr<mut, u8>
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(cfg);
        ensures normal resource_return_none();
    };

    extern fn r_get_item_nullable(cfg: ptr<mut, u8>) -> ptr<mut, u8>
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(cfg);
        ensures normal resource_return_interior(cfg, nullable);
    };

    extern fn r_observe(p: ptr<const, u8>) -> i32
    contract {
        requires resource_contract_v1;
        ensures normal resource_borrowed(p);
        ensures normal resource_return_none();
    };
"#;

// LLP64-safe declarations: __SIZE_TYPE__, __PTRDIFF_TYPE__, unsigned long long.
const R135_5_DECLS: &str = r#"
typedef __SIZE_TYPE__ r_size_t;
typedef __PTRDIFF_TYPE__ r_ssize_t;
typedef unsigned long long r_u64;
typedef long long r_i64;

struct r_timespec {
    r_i64 tv_sec;
    r_i64 tv_nsec;
};
struct r_time {
    struct r_timespec tm;
};
struct r_item {
    char name[64];
    char *alias;
    char *ptrs[4];
    int ch_notif[2];
    r_size_t fs_chunks_size;
};
struct r_cfg {
    int ch_notif[2];
    struct r_item *first;
};
struct r_holder {
    void *ptr;
    int tag;
};

void *r_alloc(void);
void r_free(void *p);
int r_out(void **slot);
int r_close_fd(int fd);
int r_strcmp(const char *a, const char *b);
int r_log(int level, const char *fmt, ...);
int r_snprintf(char *buf, r_size_t size, const char *fmt, ...);
r_ssize_t r_write(int fd, const void *buf, r_size_t n);
const char *r_chunk_name(void *ic);
int r_getpid(void);
int r_time_get(struct r_time *tm);
struct r_item *r_get_item(struct r_cfg *cfg);
struct r_item *r_get_item_nullable(struct r_cfg *cfg);
int r_observe(const void *p);
int r_unmodeled_idx(void);
"#;

fn r135_5_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "r135_5_test.qv".to_owned(),
        R135_5_CONTRACTS.to_owned(),
    )]))
    .expect("R135-5 contract fixture loads")
}

fn run(body: &str, function: &str) -> AnalysisStatus {
    let source = format!("{R135_5_DECLS}\n{body}");
    let contracts = r135_5_contracts();
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        function,
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    super::function(super::program(&result), function).status
}

#[test]
fn positive_decayed_scalar_array_member_on_bound_untracked_variadic_tail() {
    if !super::clang_available() {
        return;
    }
    // Reduced from `flb_input_chunk_has_overlimit_routes`: `o_ins` is bound-untracked
    // and `o_ins->name` (`char[64]`) decays to `char *` at a variadic data tail,
    // both alone and alongside a sibling nested call `r_chunk_name(ic)`.
    let body = r#"
int f_overlimit(struct r_cfg *cfg, void *ic, r_size_t chunk_size) {
    struct r_item *o_ins;
    o_ins = r_get_item(cfg);
    r_log(5, "%s %zu", o_ins->name, o_ins->fs_chunks_size);
    r_log(5, "%s %zu %s", r_chunk_name(ic), chunk_size, o_ins->name);
    return 0;
}
"#;
    assert_eq!(run(body, "f_overlimit"), AnalysisStatus::Safe);
}

#[test]
fn positive_decayed_scalar_array_member_in_branch_condition_call() {
    if !super::clang_available() {
        return;
    }
    // Reduced from `flb_input_name_exists`: `ins` is bound-untracked and
    // `ins->name` (`char[64]`) decays at a `Borrowed` actual inside `if (...)`.
    let body = r#"
int f_name_exists(const char *name, struct r_cfg *cfg) {
    struct r_item *ins;
    ins = r_get_item(cfg);
    if (r_strcmp(ins->name, name) == 0) {
        return 1;
    }
    return 0;
}
"#;
    assert_eq!(run(body, "f_name_exists"), AnalysisStatus::Safe);
}

#[test]
fn positive_scalar_member_cast_at_variadic_tail_with_getpid() {
    if !super::clang_available() {
        return;
    }
    // Reduced from `generate_chunk_name`: local `r_getpid()` plus
    // `(r_u64) tm.tm.tv_sec` and `(r_u64) tm.tm.tv_nsec` at variadic tail.
    let body = r#"
void f_gen_chunk_name(char *out_buf, r_size_t buf_size) {
    struct r_time tm;
    r_time_get(&tm);
    r_snprintf(out_buf, buf_size - 1, "%i-%llu.%04llu.flb",
               r_getpid(), (r_u64) tm.tm.tv_sec, (r_u64) tm.tm.tv_nsec);
}
"#;
    assert_eq!(run(body, "f_gen_chunk_name"), AnalysisStatus::Safe);
}

#[test]
fn positive_constant_index_scalar_array_element_member_at_borrowed_and_tail() {
    if !super::clang_available() {
        return;
    }
    // `p->ch_notif[1]` on both never-bound and bound-untracked roots at
    // `Borrowed` and variadic data-tail positions.
    let body = r#"
int f_const_index(struct r_cfg *cfg) {
    r_u64 val = 1;
    struct r_item *it;
    r_write(cfg->ch_notif[1], &val, sizeof(val));
    it = r_get_item(cfg);
    r_write(it->ch_notif[1], (void *) &val, sizeof(val));
    r_log(5, "%d", it->ch_notif[1]);
    return 0;
}
"#;
    assert_eq!(run(body, "f_const_index"), AnalysisStatus::Safe);
}

#[test]
fn positive_void_cast_scalar_address_at_borrowed_and_variadic_tail() {
    if !super::clang_available() {
        return;
    }
    // `(void *)&scalar_local` and `(const void *)&scalar_local` at both
    // `Borrowed` and variadic data-tail positions.
    let body = r#"
int f_void_cast_scalar(int fd) {
    r_u64 val = 42;
    r_write(fd, (void *) &val, sizeof(val));
    r_write(fd, (const void *) &val, sizeof(val));
    r_log(5, "%p %p", (void *) &val, (const void *) &val);
    return 0;
}
"#;
    assert_eq!(run(body, "f_void_cast_scalar"), AnalysisStatus::Safe);
}

#[test]
fn positive_void_cast_scalar_address_forgets_scalar_fact() {
    if !super::clang_available() {
        return;
    }
    // Passing `(void *)&flag` to a `Borrowed` callee must forget `flag == 1`,
    // so the `else` branch (which leaks `p`) remains reachable and is accused
    // as `Unsafe` rather than silently pruned as dead code.
    let body = r#"
int f_forgets_fact(int fd) {
    int flag = 1;
    void *p = r_alloc();
    if (!p) {
        return -1;
    }
    r_write(fd, (void *) &flag, sizeof(flag));
    if (flag == 1) {
        r_free(p);
        return 0;
    }
    return 1;
}
"#;
    assert_eq!(run(body, "f_forgets_fact"), AnalysisStatus::Unsafe);
}

#[test]
fn negative_pointer_array_member_decay_refused() {
    if !super::clang_available() {
        return;
    }
    // `o_ins->ptrs` is `char *ptrs[4]` (array of pointers, NOT scalars).
    let body = r#"
int f_ptr_array_decay(struct r_cfg *cfg) {
    struct r_item *o_ins;
    o_ins = r_get_item(cfg);
    r_observe(o_ins->ptrs);
    return 0;
}
"#;
    assert_eq!(run(body, "f_ptr_array_decay"), AnalysisStatus::Unknown);
}

#[test]
fn negative_void_cast_tracked_pointer_local_refused() {
    if !super::clang_available() {
        return;
    }
    // `(void *)&tracked_ptr` at both `Borrowed` and variadic data-tail positions
    // must be refused fail-closed.
    let body_borrowed = r#"
int f_void_cast_ptr_borrowed(int fd) {
    void *p = r_alloc();
    if (!p) {
        return -1;
    }
    r_write(fd, (void *) &p, sizeof(p));
    r_free(p);
    return 0;
}
"#;
    assert_eq!(
        run(body_borrowed, "f_void_cast_ptr_borrowed"),
        AnalysisStatus::Unknown
    );

    let body_tail = r#"
int f_void_cast_ptr_tail(void) {
    void *p = r_alloc();
    if (!p) {
        return -1;
    }
    r_log(5, "%p", (void *) &p);
    r_free(p);
    return 0;
}
"#;
    assert_eq!(
        run(body_tail, "f_void_cast_ptr_tail"),
        AnalysisStatus::Unknown
    );
}

#[test]
fn negative_void_cast_struct_holding_pointer_refused() {
    if !super::clang_available() {
        return;
    }
    // `(void *)&struct_with_ptr` at a variadic data tail must be refused.
    let body = r#"
int f_void_cast_struct_tail(void) {
    struct r_holder h;
    h.ptr = 0;
    h.tag = 1;
    r_log(5, "%p", (void *) &h);
    return 0;
}
"#;
    assert_eq!(
        run(body, "f_void_cast_struct_tail"),
        AnalysisStatus::Unknown
    );
}

#[test]
fn negative_non_constant_unmodeled_index_refused() {
    if !super::clang_available() {
        return;
    }
    // Non-constant unmodeled index `cfg->ch_notif[r_unmodeled_idx()]` stays refused.
    let body = r#"
int f_unmodeled_index(struct r_cfg *cfg) {
    r_u64 val = 1;
    r_write(cfg->ch_notif[r_unmodeled_idx()], &val, sizeof(val));
    return 0;
}
"#;
    assert_eq!(run(body, "f_unmodeled_index"), AnalysisStatus::Unknown);
}

#[test]
fn negative_custody_positions_refused() {
    if !super::clang_available() {
        return;
    }
    // `p->ch_notif[1]` at a `Released` position (mirroring `close(config->ch_notif[1])`
    // in `flb_engine_failed`) must stay `Unknown`.
    let body_close = r#"
int f_custody_close(struct r_cfg *cfg) {
    r_close_fd(cfg->ch_notif[1]);
    return 0;
}
"#;
    assert_eq!(run(body_close, "f_custody_close"), AnalysisStatus::Unknown);

    // Decayed scalar array member at a `Released` position must stay `Unknown`.
    let body_free = r#"
int f_custody_free(struct r_cfg *cfg) {
    struct r_item *o_ins;
    o_ins = r_get_item(cfg);
    r_free(o_ins->name);
    return 0;
}
"#;
    assert_eq!(run(body_free, "f_custody_free"), AnalysisStatus::Unknown);

    // Decayed scalar array member at an `Out` position must stay `Unknown`.
    let body_out = r#"
int f_custody_out(struct r_cfg *cfg) {
    struct r_item *o_ins;
    o_ins = r_get_item(cfg);
    r_out((void **) o_ins->name);
    return 0;
}
"#;
    assert_eq!(run(body_out, "f_custody_out"), AnalysisStatus::Unknown);
}

#[test]
fn negative_decayed_scalar_array_on_tracked_or_nullable_root_refused() {
    if !super::clang_available() {
        return;
    }
    // Tracked local allocation root: `root_untracked_only = true` refuses it.
    let body_tracked = r#"
int f_tracked_root(void) {
    struct r_item *it = (struct r_item *) r_alloc();
    if (!it) {
        return -1;
    }
    r_log(5, "%s", it->name);
    r_free(it);
    return 0;
}
"#;
    assert_eq!(run(body_tracked, "f_tracked_root"), AnalysisStatus::Unknown);

    // Unguarded nullable borrowed root: `bound_untracked` refuses nullable roots.
    let body_nullable = r#"
int f_nullable_root(struct r_cfg *cfg) {
    struct r_item *it;
    it = r_get_item_nullable(cfg);
    r_log(5, "%s", it->name);
    return 0;
}
"#;
    assert_eq!(
        run(body_nullable, "f_nullable_root"),
        AnalysisStatus::Unknown
    );
}
