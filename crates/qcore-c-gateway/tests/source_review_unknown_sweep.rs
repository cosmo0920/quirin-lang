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

//! Card S1: regression suite for the `source review Unknown` sweep in
//! `index_extent::source_observations`, with a fail-closed negative control
//! for every discharged shape plus preserved fail-closed controls for sites
//! blocked by Rule 11rb or genuine source bugs.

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

const FLB_MP: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_mp.qv");
const FLB_NOTIFICATION: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_notification.qv"
);
const WAMR_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-wamr/contracts/wamr/memory.qv");

fn extract_observations(
    tag: &str,
    source: &str,
    contracts: &ResourceContracts,
) -> BTreeMap<String, Vec<String>> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let root: PathBuf = std::env::temp_dir().join(format!(
        "qcore-s1-sweep-{}-{}-{tag}",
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
    // One case per unit: `Safe` when the review clears every function.
    let verdict = if out.is_empty() { "Safe" } else { "Unknown" };
    verdict_lock::record_running_case(source, verdict, rows);
    out
}

#[test]
fn s1_site1_flb_input_chunk_map_sentinel_and_controls() {
    if !clang_available() {
        return;
    }
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "fluent_bit/flb_mp.qv".to_owned(),
        FLB_MP.to_owned(),
    )]))
    .expect("load flb_mp contracts");

    let source = r#"
int flb_mp_validate_log_chunk(const char *data, __SIZE_TYPE__ bytes, int *out_records, __SIZE_TYPE__ *processed_bytes);
int flb_mp_validate_metric_chunk(const char *data, __SIZE_TYPE__ bytes, int *out_series, __SIZE_TYPE__ *processed_bytes);
int flb_mp_validate_trace_chunk(const char *data, __SIZE_TYPE__ bytes, int *out_contexts, __SIZE_TYPE__ *processed_bytes);
void use_offset(__SIZE_TYPE__ off);
void mutate(void);
void escape_ptr(int *p);

/* Honest: records = 0 before any &records; all three branches write both
   records and offset; immediate `if (records == 0) return -1;` eliminates
   the implicit else branch. */
int s1_input_chunk_ok(int event_type, const char *buf, __SIZE_TYPE__ len) {
    int records = 0;
    __SIZE_TYPE__ offset;
    if (event_type == 1) {
        flb_mp_validate_log_chunk(buf, len, &records, &offset);
    } else if (event_type == 2) {
        flb_mp_validate_metric_chunk(buf, len, &records, &offset);
    } else if (event_type == 3) {
        flb_mp_validate_trace_chunk(buf, len, &records, &offset);
    }
    if (records == 0) {
        return -1;
    }
    use_offset(offset);
    return 0;
}

/* Fail-closed control 1a: intervening call between join and `if (records == 0)`
   may mutate `records` through an alias taken on a branch. */
int s1_input_chunk_intervening_call_unknown(int event_type, const char *buf, __SIZE_TYPE__ len) {
    int records = 0;
    __SIZE_TYPE__ offset;
    if (event_type == 1) {
        flb_mp_validate_log_chunk(buf, len, &records, &offset);
    } else if (event_type == 2) {
        flb_mp_validate_metric_chunk(buf, len, &records, &offset);
    }
    mutate();
    if (records == 0) {
        return -1;
    }
    use_offset(offset);
    return 0;
}

/* Fail-closed control 1b: `&records` escaped BEFORE `records = 0;` and a call
   runs before the `if`, so `records` may be non-zero on the implicit else. */
int s1_input_chunk_pre_escaped_unknown(int event_type, const char *buf, __SIZE_TYPE__ len) {
    int records;
    __SIZE_TYPE__ offset;
    escape_ptr(&records);
    records = 0;
    mutate();
    if (event_type == 1) {
        flb_mp_validate_log_chunk(buf, len, &records, &offset);
    }
    if (records == 0) {
        return -1;
    }
    use_offset(offset);
    return 0;
}

/* Fail-closed control 1c: missing `if (records == 0) return -1;` leaves the
   implicit else branch reaching `use_offset(offset)`. */
int s1_input_chunk_no_guard_unknown(int event_type, const char *buf, __SIZE_TYPE__ len) {
    int records = 0;
    __SIZE_TYPE__ offset;
    if (event_type == 1) {
        flb_mp_validate_log_chunk(buf, len, &records, &offset);
    }
    use_offset(offset);
    return 0;
}
"#;

    let obs = extract_observations("site1", source, &contracts);
    assert!(
        !obs.contains_key("s1_input_chunk_ok"),
        "expected s1_input_chunk_ok to discharge, got: {:?}",
        obs.get("s1_input_chunk_ok")
    );
    assert!(
        obs.contains_key("s1_input_chunk_intervening_call_unknown"),
        "intervening call after &records must stay Unknown"
    );
    assert!(
        obs.contains_key("s1_input_chunk_pre_escaped_unknown"),
        "pre-escaped &records + call before branch must stay Unknown"
    );
    assert!(
        obs.contains_key("s1_input_chunk_no_guard_unknown"),
        "missing records == 0 guard must stay Unknown"
    );
}

#[test]
fn s1_site3_byte_accum_read_loop_and_controls() {
    if !clang_available() {
        return;
    }
    let contracts = ResourceContracts::default();
    let source = r#"
struct dispatch_item { int id; };
__PTRDIFF_TYPE__ read(int fd, void *buf, __SIZE_TYPE__ count);
void destroy_item(struct dispatch_item *d);
int is_eintr(void);

/* Honest: exact flb_engine_cancel_pending_dispatches byte-accumulation loop. */
void s1_byte_accum_ok(int fd) {
    struct dispatch_item *dispatch;
    __PTRDIFF_TYPE__ bytes;
    __SIZE_TYPE__ received;

    received = 0;
    while (1) {
        bytes = read(fd, (char *)&dispatch + received, sizeof(dispatch) - received);
        if (bytes <= 0) {
            if (bytes == -1 && is_eintr()) {
                continue;
            }
            break;
        }
        received += bytes;
        if (received != sizeof(dispatch)) {
            continue;
        }
        received = 0;
        if (dispatch != 0) {
            destroy_item(dispatch);
        }
    }
}

/* Fail-closed control 3a: received starts at 1, leaving byte 0 unwritten. */
void s1_byte_accum_nonzero_start_unknown(int fd) {
    struct dispatch_item *dispatch;
    __PTRDIFF_TYPE__ bytes;
    __SIZE_TYPE__ received;

    received = 1;
    while (1) {
        bytes = read(fd, (char *)&dispatch + received, sizeof(dispatch) - received);
        if (bytes <= 0) {
            break;
        }
        received += bytes;
        if (received != sizeof(dispatch)) {
            continue;
        }
        received = 0;
        destroy_item(dispatch);
    }
}

/* Fail-closed control 3b: missing `if (bytes <= 0)` guard. */
void s1_byte_accum_no_bytes_guard_unknown(int fd) {
    struct dispatch_item *dispatch;
    __PTRDIFF_TYPE__ bytes;
    __SIZE_TYPE__ received;

    received = 0;
    while (1) {
        bytes = read(fd, (char *)&dispatch + received, sizeof(dispatch) - received);
        received += bytes;
        if (received != sizeof(dispatch)) {
            continue;
        }
        received = 0;
        destroy_item(dispatch);
        break;
    }
}

/* Fail-closed control 3c: missing `if (received != sizeof(dispatch)) continue;`. */
void s1_byte_accum_no_size_guard_unknown(int fd) {
    struct dispatch_item *dispatch;
    __PTRDIFF_TYPE__ bytes;
    __SIZE_TYPE__ received;

    received = 0;
    while (1) {
        bytes = read(fd, (char *)&dispatch + received, sizeof(dispatch) - received);
        if (bytes <= 0) {
            break;
        }
        received += bytes;
        received = 0;
        destroy_item(dispatch);
    }
}

/* Fail-closed control 3d: dispatch used BEFORE `received != sizeof(dispatch)` check. */
void s1_byte_accum_early_use_unknown(int fd) {
    struct dispatch_item *dispatch;
    __PTRDIFF_TYPE__ bytes;
    __SIZE_TYPE__ received;

    received = 0;
    while (1) {
        bytes = read(fd, (char *)&dispatch + received, sizeof(dispatch) - received);
        if (bytes <= 0) {
            break;
        }
        received += bytes;
        destroy_item(dispatch);
        if (received != sizeof(dispatch)) {
            continue;
        }
        received = 0;
    }
}

/* Fail-closed control 3e: received not reset to 0 on loop continuation. */
void s1_byte_accum_no_reset_unknown(int fd) {
    struct dispatch_item *dispatch;
    __PTRDIFF_TYPE__ bytes;
    __SIZE_TYPE__ received;

    received = 0;
    while (1) {
        bytes = read(fd, (char *)&dispatch + received, sizeof(dispatch) - received);
        if (bytes <= 0) {
            break;
        }
        received += bytes;
        if (received != sizeof(dispatch)) {
            continue;
        }
        destroy_item(dispatch);
    }
}
"#;

    let obs = extract_observations("site3", source, &contracts);
    assert!(
        !obs.contains_key("s1_byte_accum_ok"),
        "expected s1_byte_accum_ok to discharge, got: {:?}",
        obs.get("s1_byte_accum_ok")
    );
    for ctrl in [
        "s1_byte_accum_nonzero_start_unknown",
        "s1_byte_accum_no_bytes_guard_unknown",
        "s1_byte_accum_no_size_guard_unknown",
        "s1_byte_accum_early_use_unknown",
        "s1_byte_accum_no_reset_unknown",
    ] {
        assert!(obs.contains_key(ctrl), "{ctrl} must stay Unknown");
    }
}

#[test]
fn s1_site4_wasm_copy_value_narrowed_ne_zero_and_controls() {
    if !clang_available() {
        return;
    }
    let eq_zero_contract = r#"
module contract;
extern fn u64_writer_on_eq_zero(
    inst: ptr<mut, u8>,
    out: ptr<mut, ptr<mut, u8>>
) -> u64
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(inst);
    ensures normal resource_borrowed(out);
    ensures normal resource_out_derived_nonnull_on_return(out, inst, nullable, eq, 0);
    ensures normal resource_return_none();
};
"#;
    let contracts = load_resource_contract_sources(&BTreeMap::from([
        ("wamr/memory.qv".to_owned(), WAMR_MEMORY.to_owned()),
        ("eq_zero.qv".to_owned(), eq_zero_contract.to_owned()),
    ]))
    .expect("load wamr + eq_zero contracts");

    let source = r#"
typedef unsigned int uint32_t;
typedef unsigned long long uint64_t;
uint64_t wasm_runtime_module_malloc(void *module_inst, uint64_t size, void **p_native_addr);
uint64_t u64_writer_on_eq_zero(void *inst, void **out);
void use_ptr(char *p);

/* Honest: uint64_t -> uint32_t narrowing preserves `offset != 0 ==> ret != 0`. */
uint32_t s1_wasm_copy_value_ok(void *inst, __SIZE_TYPE__ length) {
    uint32_t offset;
    char *native;
    offset = wasm_runtime_module_malloc(inst, length + 1, (void **)&native);
    if (offset != 0) {
        use_ptr(native);
    }
    return offset;
}

/* Fail-closed control 4a: narrowing `uint64_t -> uint32_t` does NOT preserve
   `offset == 0 ==> ret == 0` because `1ULL << 32` truncates to 0. */
uint32_t s1_narrowed_eq_zero_unknown(void *inst) {
    uint32_t offset;
    char *native;
    offset = u64_writer_on_eq_zero(inst, (void **)&native);
    if (offset == 0) {
        use_ptr(native);
    }
    return offset;
}

/* Fail-closed control 4b: missing `if (offset != 0)` guard. */
uint32_t s1_wasm_copy_value_unguarded_unknown(void *inst, __SIZE_TYPE__ length) {
    uint32_t offset;
    char *native;
    offset = wasm_runtime_module_malloc(inst, length + 1, (void **)&native);
    use_ptr(native);
    return offset;
}
"#;

    let obs = extract_observations("site4", source, &contracts);
    assert!(
        !obs.contains_key("s1_wasm_copy_value_ok"),
        "expected s1_wasm_copy_value_ok to discharge, got: {:?}",
        obs.get("s1_wasm_copy_value_ok")
    );
    assert!(
        obs.contains_key("s1_narrowed_eq_zero_unknown"),
        "narrowed Eq(0) must stay Unknown"
    );
    assert!(
        obs.contains_key("s1_wasm_copy_value_unguarded_unknown"),
        "unguarded native use must stay Unknown"
    );
}

#[test]
fn s1_site7_while_sentinel_invariant_and_genuine_bug_control() {
    if !clang_available() {
        return;
    }
    let contracts = ResourceContracts::default();
    let source = r#"
struct sec { int id; };
int next_opt(void);
struct sec *make_sec(void);
void show_help(void);
void show_plugin_help(int kind, struct sec *s);
void set_prop(struct sec *s);

/* Honest: flb_main_run cases 'h' and 'J' guarded by `last_plugin != -1`. */
void s1_main_run_help_ok(void) {
    int opt;
    int last_plugin = -1;
    struct sec *s;

    while ((opt = next_opt()) != -1) {
        switch (opt) {
        case 'i':
            s = make_sec();
            last_plugin = 1;
            break;
        case 'o':
            s = make_sec();
            last_plugin = 2;
            break;
        case 'h':
            if (last_plugin == -1) {
                show_help();
            } else {
                show_plugin_help(last_plugin, s);
            }
            break;
        case 'J':
            if (last_plugin == -1) {
                show_help();
            } else {
                show_plugin_help(last_plugin, s);
            }
            break;
        default:
            break;
        }
    }
}

/* Fail-closed control 7a (genuine Fluent Bit bug at src/fluent-bit.c:1557):
   `case 'p': if (s) set_prop(s);` reads uninitialized `s` when `-p` precedes `-i`/`-o`. */
void s1_main_run_case_p_bug_unknown(void) {
    int opt;
    int last_plugin = -1;
    struct sec *s;

    while ((opt = next_opt()) != -1) {
        switch (opt) {
        case 'i':
            s = make_sec();
            last_plugin = 1;
            break;
        case 'p':
            if (s) {
                set_prop(s);
            }
            break;
        default:
            break;
        }
    }
}

/* Fail-closed control 7b: one case sets `last_plugin = 3` WITHOUT initializing `s`,
   so the inductive invariant `(last_plugin != -1) ==> initialized(s)` fails. */
void s1_main_run_broken_invariant_unknown(void) {
    int opt;
    int last_plugin = -1;
    struct sec *s;

    while ((opt = next_opt()) != -1) {
        switch (opt) {
        case 'i':
            s = make_sec();
            last_plugin = 1;
            break;
        case 'x':
            last_plugin = 3;
            break;
        case 'h':
            if (last_plugin == -1) {
                show_help();
            } else {
                show_plugin_help(last_plugin, s);
            }
            break;
        default:
            break;
        }
    }
}
"#;

    let obs = extract_observations("site7", source, &contracts);
    assert!(
        !obs.contains_key("s1_main_run_help_ok"),
        "expected s1_main_run_help_ok to discharge, got: {:?}",
        obs.get("s1_main_run_help_ok")
    );
    assert!(
        obs.contains_key("s1_main_run_case_p_bug_unknown"),
        "genuine uninitialized `s` in case 'p' must stay Unknown"
    );
    assert!(
        obs.contains_key("s1_main_run_broken_invariant_unknown"),
        "broken sentinel invariant must stay Unknown"
    );
}

#[test]
fn s1_sites9_and_11_bounds_contracts_out_range_and_ret_range_with_controls() {
    if !clang_available() {
        return;
    }
    // Loading a resource contract populates `source_assumptions()`, which causes
    // `source_observations::collect` to also load default bounds providers
    // (`providers/quirin-bounds-provider-fluent-bit/contracts/fluent_bit/bounds.qv`),
    // matching the production Fluent Bit audit path.
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "fluent_bit/flb_mp.qv".to_owned(),
        FLB_MP.to_owned(),
    )]))
    .expect("load resource contracts");

    let source = r#"
int X509_digest(const void *data, const void *md_type, unsigned char *md, unsigned int *len);
int unknown_digest(const void *data, const void *md_type, unsigned char *md, unsigned int *len);
int mk_string_char_search(const char *s, int c, int len);
int unknown_search(const char *s, int c, int len);
struct mk_ptr { const char *data; __SIZE_TYPE__ len; };

/* Site 9 honest: X509_digest out_range 0..64 proves hex[digest_len * 2] < 129. */
int s1_x509_digest_ok(const void *cert, const void *md_type) {
    unsigned char digest[64];
    unsigned int digest_len = 0;
    char hex[129];
    if (X509_digest(cert, md_type, digest, &digest_len) != 1 || digest_len == 0) {
        return -1;
    }
    hex[digest_len * 2] = '\0';
    return hex[0];
}

/* Site 9 fail-closed control a: uncontracted digest callee has no out_range. */
int s1_x509_digest_uncontracted_unknown(const void *cert, const void *md_type) {
    unsigned char digest[64];
    unsigned int digest_len = 0;
    char hex[129];
    if (unknown_digest(cert, md_type, digest, &digest_len) != 1 || digest_len == 0) {
        return -1;
    }
    hex[digest_len * 2] = '\0';
    return hex[0];
}

/* Site 9 fail-closed control b: hex[128] is one byte too small for 64 * 2 == 128. */
int s1_x509_digest_too_small_unknown(const void *cert, const void *md_type) {
    unsigned char digest[64];
    unsigned int digest_len = 0;
    char hex[128];
    if (X509_digest(cert, md_type, digest, &digest_len) != 1 || digest_len == 0) {
        return -1;
    }
    hex[digest_len * 2] = '\0';
    return hex[0];
}

/* Site 11 honest: mk_string_char_search ret_range -1..2147483647 proves user[limit] < 255,
   and a bounded length read once is the same positive number as an int. */
int s1_mk_user_ok(struct mk_ptr *uri) {
    int limit;
    const int offset = 2;
    const int user_len = 255;
    char user[255];
    const __SIZE_TYPE__ len = uri->len;
    if (len <= 2 || len > 4096) {
        return -1;
    }
    limit = mk_string_char_search(uri->data + offset, '/', (int)(len - offset));
    if (limit == -1) {
        limit = (int)(len - offset);
    }
    if (limit + offset >= user_len) {
        return -1;
    }
    user[limit] = '\0';
    return user[0];
}

/* Site 11 fail-closed control c: a length above INT_MAX + 2 is negative as an int
   (rule 11rd), so user[limit] may lie before the array. */
int s1_mk_user_length_wraps_unknown(struct mk_ptr *uri) {
    int limit;
    const int offset = 2;
    const int user_len = 255;
    char user[255];
    if (uri->len <= 2) {
        return -1;
    }
    limit = mk_string_char_search(uri->data + offset, '/', (int)(uri->len - offset));
    if (limit == -1) {
        limit = (int)(uri->len - offset);
    }
    if (limit + offset >= user_len) {
        return -1;
    }
    user[limit] = '\0';
    return user[0];
}

/* Site 11 fail-closed control a: uncontracted search callee may return -2. */
int s1_mk_user_uncontracted_unknown(struct mk_ptr *uri) {
    int limit;
    const int offset = 2;
    const int user_len = 255;
    char user[255];
    if (uri->len <= 2) {
        return -1;
    }
    limit = unknown_search(uri->data + offset, '/', (int)(uri->len - offset));
    if (limit == -1) {
        limit = (int)(uri->len - offset);
    }
    if (limit + offset >= user_len) {
        return -1;
    }
    user[limit] = '\0';
    return user[0];
}

/* Site 11 fail-closed control b: user[252] is too small for limit == 252. */
int s1_mk_user_too_small_unknown(struct mk_ptr *uri) {
    int limit;
    const int offset = 2;
    const int user_len = 255;
    char user[252];
    if (uri->len <= 2) {
        return -1;
    }
    limit = mk_string_char_search(uri->data + offset, '/', (int)(uri->len - offset));
    if (limit == -1) {
        limit = (int)(uri->len - offset);
    }
    if (limit + offset >= user_len) {
        return -1;
    }
    user[limit] = '\0';
    return user[0];
}
"#;

    let obs = extract_observations("sites9_11", source, &contracts);
    assert!(
        !obs.contains_key("s1_x509_digest_ok"),
        "expected s1_x509_digest_ok to discharge, got: {:?}",
        obs.get("s1_x509_digest_ok")
    );
    assert!(
        obs.contains_key("s1_x509_digest_uncontracted_unknown"),
        "uncontracted digest must stay Unknown"
    );
    assert!(
        obs.contains_key("s1_x509_digest_too_small_unknown"),
        "hex[128] with 0..64 * 2 must stay Unknown"
    );
    assert!(
        !obs.contains_key("s1_mk_user_ok"),
        "expected s1_mk_user_ok to discharge, got: {:?}",
        obs.get("s1_mk_user_ok")
    );
    assert!(
        obs.contains_key("s1_mk_user_length_wraps_unknown"),
        "a size_t length narrowed to int must stay Unknown"
    );
    assert!(
        obs.contains_key("s1_mk_user_uncontracted_unknown"),
        "uncontracted search must stay Unknown"
    );
    assert!(
        obs.contains_key("s1_mk_user_too_small_unknown"),
        "user[252] with limit <= 252 must stay Unknown"
    );
}

#[test]
fn s1_preserved_fail_closed_sites_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = ResourceContracts::default();
    let source = r#"
struct storage_ctx { const char *rejected_limit; };
int size_to_bytes(const char *s);
void other_call(void);
void use_i64(int a, int b);

/* Site 2 (Rule 11rb): -> guard across calls MUST stay Unknown. */
void s1_site2_pointer_guard_across_call_unknown(struct storage_ctx *ctx) {
    int max_size;
    int current_size;
    if (ctx->rejected_limit) {
        max_size = size_to_bytes(ctx->rejected_limit);
        current_size = 1;
    }
    other_call();
    if (ctx->rejected_limit) {
        use_i64(current_size, max_size);
    }
}

/* Site 10 (cmt_mpack_unpack_map): seen[seen_count++] inside inner while loop
   without `break` after handler call MUST stay Unknown. */
struct cb_entry {
    const char *id;
    int (*handler)(void);
};
int str_eq(const char *a, const char *b);
int s1_site10_mpack_no_break_unknown(unsigned int entry_count, struct cb_entry *list, const char *key) {
    struct cb_entry *seen[10];
    unsigned int seen_count = 0;
    unsigned int entry_index;
    int result = 0;
    if (10 < entry_count) {
        return -1;
    }
    for (entry_index = 0; 0 == result && entry_index < entry_count; entry_index++) {
        struct cb_entry *entry = list;
        result = 42;
        while (42 == result && entry->id != 0) {
            if (str_eq(entry->id, key) == 0) {
                if (result == 42) {
                    seen[seen_count++] = entry;
                    result = entry->handler();
                }
            }
            entry++;
        }
    }
    return result;
}
"#;

    let obs = extract_observations("preserved_fail_closed", source, &contracts);
    assert!(
        obs.contains_key("s1_site2_pointer_guard_across_call_unknown"),
        "Rule 11rb -> guard across call must stay Unknown"
    );
    assert!(
        obs.contains_key("s1_site10_mpack_no_break_unknown"),
        "cmt_mpack_unpack_map without break after handler must stay Unknown"
    );
}

#[test]
fn s2_site3_flb_notification_enqueue_union_and_const_out_param_with_controls() {
    if !clang_available() {
        return;
    }
    let contracts = ResourceContracts::default();
    let source = r#"
struct input_ins { int notification_channel; };
struct output_ins { int notification_channel; };
struct filter_ins { int notification_channel; };
struct proc_ins { int notification_channel; };
struct proc_unit { int unit_type; void *ctx; struct proc_unit *next; };
struct processor { struct proc_unit *logs; struct proc_unit *metrics; struct proc_unit *traces; };
struct cfg { struct processor *proc; };

union generic_plugin_instance {
    struct input_ins *input;
    struct output_ins *output;
    struct filter_ins *filter;
    struct proc_ins *processor;
    void *generic;
};

struct input_ins *find_input_instance(const char *name, struct cfg *config);
struct output_ins *find_output_instance(const char *name, struct cfg *config);
struct filter_ins *find_filter_instance(const char *name, struct cfg *config);
int name_matches(void *ctx, const char *name);
int pipe_write(int fd, void *buf, __SIZE_TYPE__ len);
void external_call(void);

static void *find_unit_ok(const char *name, int *plugin_type, struct proc_unit *head) {
    for (; head != (void *)0; head = head->next) {
        if (head->unit_type == 1) {
            if (name_matches(head->ctx, name) == 0) {
                *plugin_type = 2;
                return head->ctx;
            }
        } else if (head->unit_type == 2) {
            if (name_matches(head->ctx, name) == 0) {
                *plugin_type = 4;
                return head->ctx;
            }
        }
    }
    return (void *)0;
}

static void *find_proc_level_ok(const char *name, int *plugin_type, struct processor *p) {
    void *result = find_unit_ok(name, plugin_type, p->logs);
    if (result == (void *)0) {
        result = find_unit_ok(name, plugin_type, p->metrics);
    }
    if (result == (void *)0) {
        result = find_unit_ok(name, plugin_type, p->traces);
    }
    return result;
}

static void *find_processor_ok(const char *name, int *plugin_type, struct cfg *config) {
    void *result = find_proc_level_ok(name, plugin_type, config->proc);
    if (result != (void *)0) {
        return result;
    }
    return (void *)0;
}

static void *find_unit_three_values(const char *name, int *plugin_type, struct proc_unit *head) {
    for (; head != (void *)0; head = head->next) {
        if (head->unit_type == 1) {
            *plugin_type = 2;
            return head->ctx;
        } else if (head->unit_type == 2) {
            *plugin_type = 4;
            return head->ctx;
        } else if (head->unit_type == 3) {
            *plugin_type = 5;
            return head->ctx;
        }
    }
    return (void *)0;
}

static void *find_unit_call_after_write(const char *name, int *plugin_type, struct proc_unit *head) {
    for (; head != (void *)0; head = head->next) {
        if (head->unit_type == 1) {
            *plugin_type = 2;
            external_call();
            return head->ctx;
        }
    }
    return (void *)0;
}

/* Honest: mirrors src/flb_notification.c::flb_notification_enqueue. */
int s2_notification_enqueue_ok(int plugin_type, const char *name, void *notif, struct cfg *config) {
    int notification_channel;
    union generic_plugin_instance plugin_instance;

    plugin_instance.generic = (void *)0;

    if (plugin_instance.generic == (void *)0 && (plugin_type == 1 || plugin_type == -1)) {
        plugin_instance.input = find_input_instance(name, config);
        notification_channel = plugin_instance.input->notification_channel;
        plugin_type = 1;
    }
    if (plugin_instance.generic == (void *)0 && (plugin_type == 3 || plugin_type == -1)) {
        plugin_instance.output = find_output_instance(name, config);
        notification_channel = plugin_instance.output->notification_channel;
        plugin_type = 3;
    }
    if (plugin_instance.generic == (void *)0 && (plugin_type == 2 || plugin_type == -1)) {
        plugin_instance.filter = find_filter_instance(name, config);
        notification_channel = plugin_instance.filter->notification_channel;
        plugin_type = 2;
    }
    if (plugin_instance.generic == (void *)0 && (plugin_type == 2 || plugin_type == -1)) {
        plugin_instance.generic = find_processor_ok(name, &plugin_type, config);
        if (plugin_instance.generic != (void *)0) {
            if (plugin_type == 2) {
                notification_channel = plugin_instance.filter->notification_channel;
            } else if (plugin_type == 4) {
                notification_channel = plugin_instance.processor->notification_channel;
            }
        }
    }

    if (plugin_instance.generic == (void *)0) {
        return -1;
    }

    return pipe_write(notification_channel, &notif, sizeof(void *));
}

/* Fail-closed control 3a: helper can write a third value (5), so the
   `if (plugin_type == 2) ... else if (plugin_type == 4)` is not exhaustive. */
int s2_notification_missing_third_value_unknown(int plugin_type, const char *name, void *notif, struct cfg *config) {
    int notification_channel;
    union generic_plugin_instance plugin_instance;

    plugin_instance.generic = (void *)0;
    if (plugin_instance.generic == (void *)0 && (plugin_type == 2 || plugin_type == -1)) {
        plugin_instance.generic = find_unit_three_values(name, &plugin_type, config->proc->logs);
        if (plugin_instance.generic != (void *)0) {
            if (plugin_type == 2) {
                notification_channel = plugin_instance.filter->notification_channel;
            } else if (plugin_type == 4) {
                notification_channel = plugin_instance.processor->notification_channel;
            }
        }
    }
    if (plugin_instance.generic == (void *)0) {
        return -1;
    }
    return pipe_write(notification_channel, &notif, sizeof(void *));
}

/* Fail-closed control 3b: intervening call between `find_processor_ok` and
   `if (plugin_type == 2)` may rewrite `plugin_type` through an alias. */
int s2_notification_intervening_call_unknown(int plugin_type, const char *name, void *notif, struct cfg *config) {
    int notification_channel;
    union generic_plugin_instance plugin_instance;

    plugin_instance.generic = (void *)0;
    if (plugin_instance.generic == (void *)0 && (plugin_type == 2 || plugin_type == -1)) {
        plugin_instance.generic = find_processor_ok(name, &plugin_type, config);
        external_call();
        if (plugin_instance.generic != (void *)0) {
            if (plugin_type == 2) {
                notification_channel = plugin_instance.filter->notification_channel;
            } else if (plugin_type == 4) {
                notification_channel = plugin_instance.processor->notification_channel;
            }
        }
    }
    if (plugin_instance.generic == (void *)0) {
        return -1;
    }
    return pipe_write(notification_channel, &notif, sizeof(void *));
}

/* Fail-closed control 3c: callee executes a call after `*plugin_type = 2;`
   before returning, which may overwrite `*plugin_type`. */
int s2_notification_helper_call_after_write_unknown(int plugin_type, const char *name, void *notif, struct cfg *config) {
    int notification_channel;
    union generic_plugin_instance plugin_instance;

    plugin_instance.generic = (void *)0;
    if (plugin_instance.generic == (void *)0 && (plugin_type == 2 || plugin_type == -1)) {
        plugin_instance.generic = find_unit_call_after_write(name, &plugin_type, config->proc->logs);
        if (plugin_instance.generic != (void *)0) {
            if (plugin_type == 2) {
                notification_channel = plugin_instance.filter->notification_channel;
            } else if (plugin_type == 4) {
                notification_channel = plugin_instance.processor->notification_channel;
            }
        }
    }
    if (plugin_instance.generic == (void *)0) {
        return -1;
    }
    return pipe_write(notification_channel, &notif, sizeof(void *));
}

/* Fail-closed control 3d: missing `plugin_instance.generic = NULL;` before the
   guarded lookup blocks leaves the union initially uninitialized. */
int s2_notification_missing_null_init_unknown(int plugin_type, const char *name, void *notif, struct cfg *config) {
    int notification_channel;
    union generic_plugin_instance plugin_instance;

    if (plugin_instance.generic == (void *)0 && (plugin_type == 1 || plugin_type == -1)) {
        plugin_instance.input = find_input_instance(name, config);
        notification_channel = plugin_instance.input->notification_channel;
    }
    if (plugin_instance.generic == (void *)0) {
        return -1;
    }
    return pipe_write(notification_channel, &notif, sizeof(void *));
}

/* Fail-closed control 3e: missing `if (plugin_instance.generic == NULL) return -1;`
   allows the lookup-failed path to reach `pipe_write`. */
int s2_notification_missing_final_null_check_unknown(int plugin_type, const char *name, void *notif, struct cfg *config) {
    int notification_channel;
    union generic_plugin_instance plugin_instance;

    plugin_instance.generic = (void *)0;
    if (plugin_instance.generic == (void *)0 && (plugin_type == 1 || plugin_type == -1)) {
        plugin_instance.input = find_input_instance(name, config);
        notification_channel = plugin_instance.input->notification_channel;
    }
    return pipe_write(notification_channel, &notif, sizeof(void *));
}
"#;

    let obs = extract_observations("s2_site3", source, &contracts);
    assert!(
        !obs.contains_key("s2_notification_enqueue_ok"),
        "expected s2_notification_enqueue_ok to discharge, got: {:?}",
        obs.get("s2_notification_enqueue_ok")
    );
    for ctrl in [
        "s2_notification_missing_third_value_unknown",
        "s2_notification_intervening_call_unknown",
        "s2_notification_helper_call_after_write_unknown",
        "s2_notification_missing_null_init_unknown",
        "s2_notification_missing_final_null_check_unknown",
    ] {
        assert!(obs.contains_key(ctrl), "{ctrl} must stay Unknown");
    }
}

#[test]
fn s3_flb_notification_enqueue_contracted_helpers_and_controls() {
    if !clang_available() {
        return;
    }
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "fluent_bit/flb_notification.qv".to_owned(),
        FLB_NOTIFICATION.to_owned(),
    )]))
    .expect("load flb_notification.qv");
    assert!(
        contracts
            .functions()
            .contains_key("find_processor_instance_internal_unit_level"),
        "fixture requires contracted find_processor_instance_internal_unit_level"
    );
    assert!(
        contracts
            .functions()
            .contains_key("find_processor_instance_internal_processor_level"),
        "fixture requires contracted find_processor_instance_internal_processor_level"
    );

    let source = r#"
struct mk_list { struct mk_list *prev; struct mk_list *next; };
struct flb_processor {
    struct mk_list logs;
    struct mk_list metrics;
    struct mk_list traces;
};
struct flb_processor_unit {
    int unit_type;
    void *ctx;
    struct mk_list _head;
};
struct flb_input_instance {
    int notification_channel;
    struct flb_processor *processor;
    struct mk_list _head;
};
struct flb_output_instance {
    int notification_channel;
    struct flb_processor *processor;
    struct mk_list _head;
};
struct flb_filter_instance {
    int notification_channel;
    struct mk_list _head;
};
struct flb_processor_instance {
    int notification_channel;
};
struct flb_config {
    struct mk_list inputs;
    struct mk_list outputs;
    struct mk_list filters;
};
struct flb_notification {
    int plugin_type;
    void *plugin_instance;
};

union generic_plugin_instance {
    struct flb_input_instance *input;
    struct flb_output_instance *output;
    struct flb_filter_instance *filter;
    struct flb_processor_instance *processor;
    void *generic;
};

int strcmp(const char *a, const char *b);
const char *flb_input_name(struct flb_input_instance *ins);
const char *flb_output_name(struct flb_output_instance *ins);
const char *flb_filter_name(struct flb_filter_instance *ins);
const char *flb_processor_instance_get_name(struct flb_processor_instance *ins);
int flb_log_check(int level);
void flb_log_print(int level, const char *file, int line, const char *fmt, ...);
int write(int fd, const void *buf, __SIZE_TYPE__ count);
int sink_int(int v);

static struct flb_input_instance *find_input_instance(char *name, struct flb_config *config) {
    struct mk_list *iterator;
    struct flb_input_instance *instance;
    for (iterator = (&config->inputs)->next; iterator != (&config->inputs); iterator = iterator->next) {
        instance = ({
            const __typeof__(((struct flb_input_instance *)0)->_head) *__mptr = (iterator);
            (struct flb_input_instance *)((char *)__mptr - __builtin_offsetof(struct flb_input_instance, _head));
        });
        if (strcmp(flb_input_name(instance), name) == 0) {
            return instance;
        }
    }
    return ((void *)0);
}

static struct flb_output_instance *find_output_instance(char *name, struct flb_config *config) {
    struct mk_list *iterator;
    struct flb_output_instance *instance;
    for (iterator = (&config->outputs)->next; iterator != (&config->outputs); iterator = iterator->next) {
        instance = ({
            const __typeof__(((struct flb_output_instance *)0)->_head) *__mptr = (iterator);
            (struct flb_output_instance *)((char *)__mptr - __builtin_offsetof(struct flb_output_instance, _head));
        });
        if (strcmp(flb_output_name(instance), name) == 0) {
            return instance;
        }
    }
    return ((void *)0);
}

static struct flb_filter_instance *find_filter_instance(char *name, struct flb_config *config) {
    struct mk_list *iterator;
    struct flb_filter_instance *instance;
    for (iterator = (&config->filters)->next; iterator != (&config->filters); iterator = iterator->next) {
        instance = ({
            const __typeof__(((struct flb_filter_instance *)0)->_head) *__mptr = (iterator);
            (struct flb_filter_instance *)((char *)__mptr - __builtin_offsetof(struct flb_filter_instance, _head));
        });
        if (strcmp(flb_filter_name(instance), name) == 0) {
            return instance;
        }
    }
    return ((void *)0);
}

/* Contracted in fluent_bit/flb_notification.qv (resource_borrowed + resource_return_none). */
static void *find_processor_instance_internal_unit_level(
    char *name,
    int *plugin_type,
    struct mk_list *processor_unit_list)
{
    struct mk_list *iterator;
    struct flb_processor_unit *processor_unit;
    struct flb_filter_instance *filter_instance;
    struct flb_processor_instance *processor_instance;

    for (iterator = (processor_unit_list)->next; iterator != (processor_unit_list); iterator = iterator->next) {
        processor_unit = ({
            const __typeof__(((struct flb_processor_unit *)0)->_head) *__mptr = (iterator);
            (struct flb_processor_unit *)((char *)__mptr - __builtin_offsetof(struct flb_processor_unit, _head));
        });
        if (processor_unit->unit_type == 1) {
            filter_instance = (struct flb_filter_instance *) processor_unit->ctx;
            if (strcmp(flb_filter_name(filter_instance), name) == 0) {
                *plugin_type = 2;
                return (void *) filter_instance;
            }
        } else if (processor_unit->unit_type == 0) {
            processor_instance = (struct flb_processor_instance *) processor_unit->ctx;
            if (strcmp(flb_processor_instance_get_name(processor_instance), name) == 0) {
                *plugin_type = 4;
                return (void *) processor_instance;
            }
        }
    }
    return ((void *)0);
}

/* Contracted in fluent_bit/flb_notification.qv (resource_borrowed + resource_return_none). */
static void *find_processor_instance_internal_processor_level(
    char *name,
    int *plugin_type,
    struct flb_processor *processor)
{
    void *result;
    result = find_processor_instance_internal_unit_level(name, plugin_type, &processor->logs);
    if (result == ((void *)0)) {
        result = find_processor_instance_internal_unit_level(name, plugin_type, &processor->metrics);
    }
    if (result == ((void *)0)) {
        result = find_processor_instance_internal_unit_level(name, plugin_type, &processor->traces);
    }
    return result;
}

static void *find_processor_instance(
    char *name,
    int *plugin_type,
    struct flb_config *config)
{
    struct flb_output_instance *output_instance;
    struct flb_input_instance *input_instance;
    struct mk_list *iterator;
    void *result;

    for (iterator = (&config->inputs)->next; iterator != (&config->inputs); iterator = iterator->next) {
        input_instance = ({
            const __typeof__(((struct flb_input_instance *)0)->_head) *__mptr = (iterator);
            (struct flb_input_instance *)((char *)__mptr - __builtin_offsetof(struct flb_input_instance, _head));
        });
        result = find_processor_instance_internal_processor_level(name, plugin_type, input_instance->processor);
        if (result != ((void *)0)) {
            return result;
        }
    }
    for (iterator = (&config->outputs)->next; iterator != (&config->outputs); iterator = iterator->next) {
        output_instance = ({
            const __typeof__(((struct flb_output_instance *)0)->_head) *__mptr = (iterator);
            (struct flb_output_instance *)((char *)__mptr - __builtin_offsetof(struct flb_output_instance, _head));
        });
        result = find_processor_instance_internal_processor_level(name, plugin_type, output_instance->processor);
        if (result != ((void *)0)) {
            return result;
        }
    }
    return ((void *)0);
}

/* Honest: exact preprocessed AST shape of src/flb_notification.c::flb_notification_enqueue
   with fluent_bit/flb_notification.qv contracts loaded. */
int s3_flb_notification_enqueue_real_ast_ok(
    int plugin_type,
    char *instance_name,
    struct flb_notification *notification,
    struct flb_config *config)
{
    int notification_channel;
    union generic_plugin_instance plugin_instance;
    int result;

    plugin_instance.generic = ((void *)0);

    if (plugin_instance.generic == ((void *)0) && (plugin_type == 1 || plugin_type == -1)) {
        plugin_instance.input = find_input_instance(instance_name, config);
        notification_channel = plugin_instance.input->notification_channel;
        plugin_type = 1;
    }
    if (plugin_instance.generic == ((void *)0) && (plugin_type == 3 || plugin_type == -1)) {
        plugin_instance.output = find_output_instance(instance_name, config);
        notification_channel = plugin_instance.output->notification_channel;
        plugin_type = 3;
    }
    if (plugin_instance.generic == ((void *)0) && (plugin_type == 2 || plugin_type == -1)) {
        plugin_instance.filter = find_filter_instance(instance_name, config);
        notification_channel = plugin_instance.filter->notification_channel;
        plugin_type = 2;
    }
    if (plugin_instance.generic == ((void *)0) && (plugin_type == 2 || plugin_type == -1)) {
        plugin_instance.generic = find_processor_instance(instance_name, &plugin_type, config);
        if (plugin_instance.generic != ((void *)0)) {
            if (plugin_type == 2) {
                notification_channel = plugin_instance.filter->notification_channel;
            } else if (plugin_type == 4) {
                notification_channel = plugin_instance.processor->notification_channel;
            }
        }
    }
    if (plugin_instance.generic == ((void *)0)) {
        if (flb_log_check(1)) {
            flb_log_print(1, ((void *)0), 0, "cannot enqueue notification", instance_name, plugin_type);
        }
        return -1;
    }

    notification->plugin_type = plugin_type;
    notification->plugin_instance = plugin_instance.generic;

    result = write(notification_channel, &notification, sizeof(void *));
    if (result == -1) {
        return -1;
    }
    return 0;
}

/* Fail-closed control: contracted helper without `resource_written` in its
   contract MUST NOT discharge an uninitialized out-param directly via
   `return_correlated_writes` (contract precedence preserved). */
int s3_contracted_helper_uninit_out_param_stays_unknown(
    char *name,
    struct flb_processor *processor)
{
    int plugin_type;
    void *found = find_processor_instance_internal_processor_level(name, &plugin_type, processor);
    if (found != ((void *)0)) {
        return sink_int(plugin_type);
    }
    return -1;
}

/* Fail-closed control: missing one of the two constant cases (`plugin_type == 4`)
   leaves `notification_channel` uninitialized on that path. */
int s3_flb_notification_enqueue_missing_case_unknown(
    int plugin_type,
    char *instance_name,
    struct flb_notification *notification,
    struct flb_config *config)
{
    int notification_channel;
    union generic_plugin_instance plugin_instance;

    plugin_instance.generic = ((void *)0);
    if (plugin_instance.generic == ((void *)0) && (plugin_type == 2 || plugin_type == -1)) {
        plugin_instance.generic = find_processor_instance(instance_name, &plugin_type, config);
        if (plugin_instance.generic != ((void *)0)) {
            if (plugin_type == 2) {
                notification_channel = plugin_instance.filter->notification_channel;
            }
        }
    }
    if (plugin_instance.generic == ((void *)0)) {
        return -1;
    }
    return write(notification_channel, &notification, sizeof(void *));
}
"#;

    let obs = extract_observations("s3_flb_notif_contracted", source, &contracts);
    assert!(
        !obs.contains_key("s3_flb_notification_enqueue_real_ast_ok"),
        "expected s3_flb_notification_enqueue_real_ast_ok to discharge, got: {:?}",
        obs.get("s3_flb_notification_enqueue_real_ast_ok")
    );
    for ctrl in [
        "s3_contracted_helper_uninit_out_param_stays_unknown",
        "s3_flb_notification_enqueue_missing_case_unknown",
    ] {
        assert!(
            obs.contains_key(ctrl),
            "{ctrl} must stay Unknown; obs={obs:?}"
        );
    }
}

#[test]
fn s2_preserved_fail_closed_rule_11rb_sites_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = ResourceContracts::default();
    let source = r#"
struct help_ins { unsigned int flags; void *config; };
void *get_tls_map(void *cfg);
void *get_http_map(void *cfg);
void destroy_map(void *m);
void pack_array(int n);

/* Site 2 (src/flb_help.c::flb_help_output): `ins->flags & 4` is a `->`
   guard across intervening calls -> MUST stay Unknown (Rule 11rb). */
void s2_help_output_tls_flag_across_call_unknown(struct help_ins *ins) {
    void *tls_config_map;
    if (ins->flags & 4) {
        tls_config_map = get_tls_map(ins->config);
    }
    pack_array(1);
    if (ins->flags & 2) {
        void *http_map = get_http_map(ins->config);
        destroy_map(http_map);
    }
    if (ins->flags & 4) {
        destroy_map(tls_config_map);
    }
}

struct sp_window { int type; };
struct sp_task { int aggregate_keys; struct sp_window window; void *stream; };
int sp_process_data_aggr(struct sp_task *task);
int flb_sp_window_populate(struct sp_task *task);
void flb_sp_window_prune(struct sp_task *task);
void sp_append(char *buf, __SIZE_TYPE__ sz, void *stream);
void sp_free(char *buf);

static void package_results_local(char **out_buf, __SIZE_TYPE__ *out_size) {
    *out_buf = (char *)0;
    *out_size = 0;
}

static int sp_process_data_local(char **out_buf, __SIZE_TYPE__ *out_size, int count) {
    if (count <= 0) {
        return 0;
    }
    *out_buf = (char *)0;
    *out_size = (__SIZE_TYPE__)count;
    return count;
}

/* Site 4 (src/stream_processor/flb_sp.c::flb_sp_do): `task->aggregate_keys`
   is a `->` guard across `sp_process_data_aggr(task)` and external
   `flb_sp_window_populate(task)` -> MUST stay Unknown (Rule 11rb). */
void s2_flb_sp_do_task_guard_across_call_unknown(struct sp_task *task, int count) {
    int ret;
    char *out_buf;
    __SIZE_TYPE__ out_size;

    if (task->aggregate_keys == 1) {
        ret = sp_process_data_aggr(task);
        if (ret == -1) {
            return;
        }
        if (flb_sp_window_populate(task) == -1) {
            return;
        }
        if (task->window.type == 0) {
            package_results_local(&out_buf, &out_size);
            flb_sp_window_prune(task);
        }
    } else {
        ret = sp_process_data_local(&out_buf, &out_size, count);
        if (ret == -1) {
            return;
        }
    }

    if (ret == 0) {
        return;
    }

    if (task->aggregate_keys != 1 || task->window.type == 0) {
        if (task->stream) {
            sp_append(out_buf, out_size, task->stream);
        } else {
            sp_free(out_buf);
        }
    }
}
"#;

    let obs = extract_observations("s2_preserved_11rb", source, &contracts);
    assert!(
        obs.contains_key("s2_help_output_tls_flag_across_call_unknown"),
        "Rule 11rb: ins->flags & TLS across calls must stay Unknown"
    );
    assert!(
        obs.contains_key("s2_flb_sp_do_task_guard_across_call_unknown"),
        "Rule 11rb: task->aggregate_keys across calls must stay Unknown"
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/source_review_unknown_sweep.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[
        ("fluent_bit/flb_mp.qv", FLB_MP),
        ("fluent_bit/flb_notification.qv", FLB_NOTIFICATION),
        ("wamr/memory.qv", WAMR_MEMORY),
    ]);
    let session = verdict_lock::replay_suite(
        "source_review_unknown_sweep",
        "unit",
        "fluent_bit/flb_mp+flb_notification+wamr/memory",
        &contracts_sha,
        &[
            (
                "s1_site1_flb_input_chunk_map_sentinel_and_controls",
                s1_site1_flb_input_chunk_map_sentinel_and_controls as fn(),
            ),
            (
                "s1_site3_byte_accum_read_loop_and_controls",
                s1_site3_byte_accum_read_loop_and_controls as fn(),
            ),
            (
                "s1_site4_wasm_copy_value_narrowed_ne_zero_and_controls",
                s1_site4_wasm_copy_value_narrowed_ne_zero_and_controls as fn(),
            ),
            (
                "s1_site7_while_sentinel_invariant_and_genuine_bug_control",
                s1_site7_while_sentinel_invariant_and_genuine_bug_control as fn(),
            ),
            (
                "s1_sites9_and_11_bounds_contracts_out_range_and_ret_range_with_controls",
                s1_sites9_and_11_bounds_contracts_out_range_and_ret_range_with_controls as fn(),
            ),
            (
                "s1_preserved_fail_closed_sites_stay_unknown",
                s1_preserved_fail_closed_sites_stay_unknown as fn(),
            ),
            (
                "s2_site3_flb_notification_enqueue_union_and_const_out_param_with_controls",
                s2_site3_flb_notification_enqueue_union_and_const_out_param_with_controls as fn(),
            ),
            (
                "s3_flb_notification_enqueue_contracted_helpers_and_controls",
                s3_flb_notification_enqueue_contracted_helpers_and_controls as fn(),
            ),
            (
                "s2_preserved_fail_closed_rule_11rb_sites_stay_unknown",
                s2_preserved_fail_closed_rule_11rb_sites_stay_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/source_review_unknown_sweep.verdicts.lock"
    ));
}
