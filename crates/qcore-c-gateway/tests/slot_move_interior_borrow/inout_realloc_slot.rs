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

//! Card **R134-5** (gateway rule 117): in-out reallocated buffer slots.
//!
//! Covers:
//! 1. Positive fixtures: temp-guarded nullable slot reallocation
//!    (`tmp = flb_sds_cat(*buffer, ...); if (!tmp) return -1; *buffer = tmp;`)
//!    and non-nullable direct reallocation (`*buffer = xrealloc(*buffer, ...);`),
//!    their derived `resource_slot_moved(buffer, nonnull)` summaries, and
//!    callers passing `&local`.
//! 2. Leaky fixture reduced from `flb_json.c` (`json_append_escaped_string` /
//!    `json_append_indent`): `*buffer = flb_sds_cat(*buffer, ...); if (!*buffer)
//!    return -1;` overwrites `*buffer` with `NULL` on OOM while `flb_sds_cat`
//!    leaves the input owned -> `Unsafe` (`Leak`), and publishes no summary.
//! 3. Negative fixtures (must stay `Unknown`): escaping/storing/aliasing `p`,
//!    freeing `*p`, returning `*p`, co-actual alias `*p` in another actual,
//!    recursive helper, caller passing a NULL slot, and caller using an old
//!    alias after the slot move.
//!
//! All fixture declarations follow `docs/development/windows-types.md`
//! (`__SIZE_TYPE__` for `size_t`).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ResourceContracts, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::{clang_available, summary_of};

// `__SIZE_TYPE__` keeps `size_t` identical across LP64 Linux and LLP64 Windows.
const SDS_PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef char *flb_sds_t;
flb_sds_t flb_sds_create_size(size_t size);
void flb_sds_destroy(flb_sds_t s);
flb_sds_t flb_sds_cat(flb_sds_t s, const char *str, int len);
size_t flb_sds_len(flb_sds_t s);
flb_sds_t xrealloc(flb_sds_t s, size_t n);
void use_str(const char *s);
";

const EXTRA_CONTRACTS: &str = r#"
module contract;

extern fn xrealloc(s: ptr<mut, u8>, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(s, nonnull);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_reallocated(s, nonnull);
};

extern fn use_str(s: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_none();
};

extern fn flb_sds_destroy(s: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(s, nullable);
    ensures normal resource_return_none();
};
"#;

fn sds_contracts() -> ResourceContracts {
    let sds_qv = include_str!(
        "../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv"
    );
    load_resource_contract_sources(&BTreeMap::from([
        ("sds_lifetime.qv".to_owned(), sds_qv.to_owned()),
        (
            "inout_realloc_extra.qv".to_owned(),
            EXTRA_CONTRACTS.to_owned(),
        ),
    ]))
    .expect("sds_lifetime + extra contracts load")
}

fn analyze(body: &str, name: &str) -> (AnalysisStatus, Vec<String>) {
    let source = format!("{SDS_PRELUDE}\n{body}\n");
    let contracts = sds_contracts();
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        name,
        &contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let summary = summary_of(&result)
        .expect("program summary")
        .functions
        .get(name)
        .unwrap_or_else(|| panic!("missing function `{name}`"));
    let kinds = summary
        .diagnostics
        .iter()
        .map(|d| format!("{:?}", d.kind))
        .collect();
    (summary.status, kinds)
}

#[test]
fn temp_guarded_slot_realloc_is_safe_and_publishes_slot_move_summary() {
    if !clang_available() {
        return;
    }
    let helper = "\
static int append_safe(flb_sds_t *buffer) {
    flb_sds_t tmp;
    tmp = flb_sds_cat(*buffer, \" \", 1);
    if (tmp == 0) {
        return -1;
    }
    *buffer = tmp;
    return 0;
}";
    let (h_status, h_kinds) = analyze(helper, "append_safe");
    assert_eq!(h_status, AnalysisStatus::Safe, "{h_kinds:?}");

    // Caller passing `&local` where `local` holds one owned object is Safe.
    let with_caller = format!(
        "{helper}
int caller(void) {{
    flb_sds_t buf = flb_sds_create_size(16);
    if (buf == 0) {{ return -1; }}
    if (append_safe(&buf) != 0) {{
        flb_sds_destroy(buf);
        return -1;
    }}
    flb_sds_destroy(buf);
    return 0;
}}"
    );
    let (c_status, c_kinds) = analyze(&with_caller, "caller");
    assert_eq!(c_status, AnalysisStatus::Safe, "{c_kinds:?}");

    // Caller that forgets to free `buf` after calling `append_safe(&buf)` leaks.
    let leaky_caller = format!(
        "{helper}
int caller_leak(void) {{
    flb_sds_t buf = flb_sds_create_size(16);
    if (buf == 0) {{ return -1; }}
    append_safe(&buf);
    return 0;
}}"
    );
    let (l_status, l_kinds) = analyze(&leaky_caller, "caller_leak");
    assert_eq!(l_status, AnalysisStatus::Unsafe, "{l_kinds:?}");
    assert!(
        l_kinds.iter().any(|k| k.contains("Leak")),
        "expected Leak: {l_kinds:?}"
    );
}

#[test]
fn nonnull_direct_slot_realloc_is_safe_and_publishes_slot_move_summary() {
    if !clang_available() {
        return;
    }
    let src = "\
static void grow_slot(flb_sds_t *buffer, size_t n) {
    *buffer = xrealloc(*buffer, n);
}
int caller(void) {
    flb_sds_t buf = flb_sds_create_size(16);
    if (buf == 0) { return -1; }
    grow_slot(&buf, 32);
    flb_sds_destroy(buf);
    return 0;
}";
    let (h_status, h_kinds) = analyze(src, "grow_slot");
    assert_eq!(h_status, AnalysisStatus::Safe, "{h_kinds:?}");
    let (c_status, c_kinds) = analyze(src, "caller");
    assert_eq!(c_status, AnalysisStatus::Safe, "{c_kinds:?}");
}

#[test]
fn direct_nullable_overwrite_reports_leak_and_publishes_no_summary() {
    if !clang_available() {
        return;
    }
    // Reduced directly from `src/flb_json.c:184-187` (`json_append_escaped_string`):
    // `flb_sds_cat` returns NULL on OOM while leaving the input owned; overwriting
    // `*buffer` directly leaks the pre-call allocation on the failure path.
    let src = "\
static int append_direct_nullable(flb_sds_t *buffer) {
    *buffer = flb_sds_cat(*buffer, \"\\\"\", 1);
    if (*buffer == ((void *)0)) {
        return -1;
    }
    return 0;
}
int caller(void) {
    flb_sds_t buf = flb_sds_create_size(16);
    if (buf == 0) { return -1; }
    if (append_direct_nullable(&buf) != 0) {
        flb_sds_destroy(buf);
        return -1;
    }
    flb_sds_destroy(buf);
    return 0;
}";
    let (h_status, h_kinds) = analyze(src, "append_direct_nullable");
    assert_eq!(h_status, AnalysisStatus::Unsafe, "{h_kinds:?}");
    assert!(
        h_kinds.iter().any(|k| k.contains("Leak")),
        "expected Leak: {h_kinds:?}"
    );
    // Unsafe helper must not publish a summary: caller stays Unknown (never Safe).
    let (c_status, c_kinds) = analyze(src, "caller");
    assert_eq!(c_status, AnalysisStatus::Unknown, "{c_kinds:?}");

    // Loop shape reduced directly from `src/flb_json.c:161-173` (`json_append_indent`):
    let loop_src = "\
static int json_append_indent_shape(flb_sds_t *buffer, size_t depth, size_t spaces) {
    size_t index;
    for (index = 0; index < depth * spaces; index++) {
        *buffer = flb_sds_cat(*buffer, \" \", 1);
        if (*buffer == ((void *)0)) {
            return -1;
        }
    }
    return 0;
}";
    let (l_status, l_kinds) = analyze(loop_src, "json_append_indent_shape");
    assert_ne!(l_status, AnalysisStatus::Safe, "{l_kinds:?}");

    // Escaped-string shape reduced from `src/flb_json.c:175-238` (`json_append_escaped_string`):
    let esc_src = "\
static int json_append_escaped_shape(flb_sds_t *buffer, const char *value, size_t length) {
    static const char hex[] = \"0123456789abcdef\";
    size_t index;
    char escaped[6];
    unsigned char c;
    *buffer = flb_sds_cat(*buffer, \"\\\"\", 1);
    if (*buffer == ((void *)0)) { return -1; }
    for (index = 0; index < length; index++) {
        c = (unsigned char) value[index];
        if (c == '\"' || c == '\\\\') {
            escaped[0] = '\\\\';
            escaped[1] = (char) c;
            *buffer = flb_sds_cat(*buffer, escaped, 2);
        } else if (c == '\\b') {
            *buffer = flb_sds_cat(*buffer, \"\\\\b\", 2);
        } else if (c == '\\f') {
            *buffer = flb_sds_cat(*buffer, \"\\\\f\", 2);
        } else if (c == '\\n') {
            *buffer = flb_sds_cat(*buffer, \"\\\\n\", 2);
        } else if (c == '\\r') {
            *buffer = flb_sds_cat(*buffer, \"\\\\r\", 2);
        } else if (c == '\\t') {
            *buffer = flb_sds_cat(*buffer, \"\\\\t\", 2);
        } else if (c < 0x20) {
            escaped[0] = '\\\\';
            escaped[1] = 'u';
            escaped[2] = '0';
            escaped[3] = '0';
            escaped[4] = hex[(c >> 4) & 0x0f];
            escaped[5] = hex[c & 0x0f];
            *buffer = flb_sds_cat(*buffer, escaped, sizeof(escaped));
        } else {
            *buffer = flb_sds_cat(*buffer, (const char *) &value[index], 1);
        }
        if (*buffer == ((void *)0)) { return -1; }
    }
    *buffer = flb_sds_cat(*buffer, \"\\\"\", 1);
    if (*buffer == ((void *)0)) { return -1; }
    return 0;
}";
    let (e_status, e_kinds) = analyze(esc_src, "json_append_escaped_shape");
    // 10 `flb_sds_cat` sites exceed `MAX_SLOT_REALLOCS = 8`: stays fail-closed Unknown.
    assert_eq!(e_status, AnalysisStatus::Unknown, "{e_kinds:?}");
}

#[test]
fn near_miss_slot_uses_stay_unknown() {
    if !clang_available() {
        return;
    }
    for (label, helper) in [
        (
            "escapes_slot_pointer",
            "static flb_sds_t *bad(flb_sds_t *buffer) { *buffer = xrealloc(*buffer, 8); return buffer; }",
        ),
        (
            "aliases_slot_pointer",
            "static void bad(flb_sds_t *buffer) { flb_sds_t *q = buffer; *q = xrealloc(*q, 8); }",
        ),
        (
            "frees_slot_pointee",
            "static void bad(flb_sds_t *buffer) { *buffer = xrealloc(*buffer, 8); flb_sds_destroy(*buffer); }",
        ),
        (
            "returns_slot_pointee",
            "static flb_sds_t bad(flb_sds_t *buffer) { *buffer = xrealloc(*buffer, 8); return *buffer; }",
        ),
        (
            "co_actual_alias",
            "static int bad(flb_sds_t *buffer) { flb_sds_t tmp = flb_sds_cat(*buffer, *buffer, 1); if (!tmp) return -1; *buffer = tmp; return 0; }",
        ),
    ] {
        let src = format!(
            "{helper}
int caller(void) {{
    flb_sds_t buf = flb_sds_create_size(16);
    if (buf == 0) {{ return -1; }}
    bad(&buf);
    flb_sds_destroy(buf);
    return 0;
}}"
        );
        let (h_status, h_kinds) = analyze(&src, "bad");
        assert_ne!(
            h_status,
            AnalysisStatus::Safe,
            "{label} helper must not be Safe: {h_kinds:?}"
        );
        let (c_status, c_kinds) = analyze(&src, "caller");
        assert_eq!(
            c_status,
            AnalysisStatus::Unknown,
            "{label} caller must stay Unknown: {c_kinds:?}"
        );
    }

    // Caller passing a NULL slot to a nonnull rule-117 summary is refused.
    let null_caller = "\
static void grow_slot(flb_sds_t *buffer, size_t n) {
    *buffer = xrealloc(*buffer, n);
}
int caller_null(void) {
    flb_sds_t buf = 0;
    grow_slot(&buf, 32);
    return 0;
}";
    let (status, kinds) = analyze(null_caller, "caller_null");
    assert_eq!(status, AnalysisStatus::Unknown, "{kinds:?}");

    // Caller reading an old alias after a rule-117 slot move is refused.
    let alias_caller = "\
static void grow_slot(flb_sds_t *buffer, size_t n) {
    *buffer = xrealloc(*buffer, n);
}
int caller_alias(void) {
    flb_sds_t buf = flb_sds_create_size(16);
    flb_sds_t old;
    if (buf == 0) { return -1; }
    old = buf;
    grow_slot(&buf, 32);
    use_str(old);
    flb_sds_destroy(buf);
    return 0;
}";
    let (status, kinds) = analyze(alias_caller, "caller_alias");
    assert_eq!(status, AnalysisStatus::Unknown, "{kinds:?}");

    // Recursive helper publishes no summary: caller stays Unknown.
    let rec_caller = "\
static void grow_rec(flb_sds_t *buffer, int n) {
    *buffer = xrealloc(*buffer, 8);
    if (n > 0) { grow_rec(buffer, n - 1); }
}
int caller_rec(void) {
    flb_sds_t buf = flb_sds_create_size(16);
    if (buf == 0) { return -1; }
    grow_rec(&buf, 2);
    flb_sds_destroy(buf);
    return 0;
}";
    let (status, kinds) = analyze(rec_caller, "caller_rec");
    assert_eq!(status, AnalysisStatus::Unknown, "{kinds:?}");
}

/// Regression for `out_datadog/datadog_remap.c:66` and `out_gcs/gcs.c:655`:
/// when an in-out reallocated slot is undecided (`SlotExitOutcome::Refuse`,
/// emitting `Unsupported: inout-realloc-slot-undecided`), its target site(s)
/// must not be promoted into a false-positive `Leak` (`Unsafe`). Both shapes
/// stay fail-closed `Unknown` (never `Safe`).
#[test]
fn undecided_slot_does_not_promote_reallocated_site_to_leak() {
    if !clang_available() {
        return;
    }
    // Conditional realloc join (`out_datadog/datadog_remap.c:36-66` shape).
    let datadog_shape = "\
static int append_kv(int need_sep, const char *val, int val_len, flb_sds_t *dd_tags_buf) {
    flb_sds_t tmp;
    if (need_sep != 0) {
        tmp = flb_sds_cat(*dd_tags_buf, \",\", 1);
        if (!tmp) { return -1; }
        *dd_tags_buf = tmp;
    }
    tmp = flb_sds_cat(*dd_tags_buf, val, val_len);
    if (!tmp) { return -1; }
    *dd_tags_buf = tmp;
    return 0;
}";
    let (d_status, d_kinds) = analyze(datadog_shape, "append_kv");
    assert_eq!(d_status, AnalysisStatus::Unknown, "{d_kinds:?}");
    assert!(
        !d_kinds.iter().any(|k| k.contains("Leak")),
        "undecided slot must not emit false Leak: {d_kinds:?}"
    );

    // Uncontracted call after `*payload = tmp` (`out_gcs/gcs.c:648-655` shape).
    let gcs_shape = "\
void uncontracted_mock(const char *name);
static int fetch_token(const char *resp, int resp_len, flb_sds_t *payload) {
    flb_sds_t tmp;
    tmp = flb_sds_cat(*payload, resp, resp_len);
    if (!tmp) { return -1; }
    *payload = tmp;
    uncontracted_mock(\"MetadataToken\");
    return 0;
}";
    let (g_status, g_kinds) = analyze(gcs_shape, "fetch_token");
    assert_eq!(g_status, AnalysisStatus::Unknown, "{g_kinds:?}");
    assert!(
        !g_kinds.iter().any(|k| k.contains("Leak")),
        "undecided slot after uncontracted call must not emit false Leak: {g_kinds:?}"
    );
}

/// Regression for `out_arvancloud_cloudlogs/arvancloud_cloudlogs_conf.c:63`
/// and `out_calyptia/calyptia.c:758`: when `member_release::guard_unit_callees`
/// refuses `ctx` (`UnknownAlias`) before a same-TU destructor because `ctx`
/// owns tracked sub-custody (`ctx->scheme`), the child obligation is withdrawn
/// to `Unknown` rather than promoted to a false-positive `Leak` (`Unsafe`).
/// Leaking `ctx` itself without calling the destructor still reports `Leak`.
#[test]
fn same_tu_destructor_sub_custody_refusal_does_not_promote_child_to_leak() {
    if !clang_available() {
        return;
    }
    let src = "\
struct plugin_ctx {
    flb_sds_t scheme;
    int has_key;
};
void *xcalloc(size_t nmemb, size_t size);
void xfree(void *p);
static void plugin_ctx_destroy(struct plugin_ctx *ctx) {
    if (!ctx) { return; }
    if (ctx->scheme) {
        flb_sds_destroy(ctx->scheme);
    }
    xfree(ctx);
}
static struct plugin_ctx *plugin_ctx_create(int has_key) {
    struct plugin_ctx *ctx = xcalloc(1, sizeof(struct plugin_ctx));
    if (!ctx) { return 0; }
    ctx->scheme = flb_sds_create_size(16);
    if (!ctx->scheme) {
        plugin_ctx_destroy(ctx);
        return 0;
    }
    if (!has_key) {
        plugin_ctx_destroy(ctx);
        return 0;
    }
    return ctx;
}
static struct plugin_ctx *plugin_ctx_real_leak(int has_key) {
    struct plugin_ctx *ctx = xcalloc(1, sizeof(struct plugin_ctx));
    if (!ctx) { return 0; }
    if (!has_key) {
        return 0;
    }
    return ctx;
}";
    let extra_qv = r#"
module contract;

extern fn xcalloc(nmemb: usize, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(nmemb);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn xfree(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
"#;
    let sds_qv = include_str!(
        "../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv"
    );
    let contracts = load_resource_contract_sources(&BTreeMap::from([
        ("sds_lifetime.qv".to_owned(), sds_qv.to_owned()),
        (
            "inout_realloc_extra.qv".to_owned(),
            EXTRA_CONTRACTS.to_owned(),
        ),
        ("destructor_extra.qv".to_owned(), extra_qv.to_owned()),
    ]))
    .expect("contracts load");
    let source = format!("{SDS_PRELUDE}\n{src}\n");
    let run = |function: &str| {
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            function,
            &contracts,
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
        let summary = summary_of(&result)
            .expect("program summary")
            .functions
            .get(function)
            .unwrap_or_else(|| panic!("missing function `{function}`"));
        let kinds: Vec<String> = summary
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect();
        (summary.status, kinds)
    };
    let (ok_status, ok_kinds) = run("plugin_ctx_create");
    assert_eq!(ok_status, AnalysisStatus::Unknown, "{ok_kinds:?}");
    assert!(
        !ok_kinds.iter().any(|k| k.contains("Leak")),
        "same-TU destructor refusal must not emit false child Leak: {ok_kinds:?}"
    );
    let (leak_status, leak_kinds) = run("plugin_ctx_real_leak");
    assert_eq!(leak_status, AnalysisStatus::Unsafe, "{leak_kinds:?}");
    assert!(
        leak_kinds.iter().any(|k| k.contains("Leak")),
        "real leak of ctx must still report Leak: {leak_kinds:?}"
    );
}

/// Regression for `out_gelf/gelf.c:279`: when `*out_buf = sbuf.data;` is
/// refused as `Unsupported`, `sbuf.data`'s live frame-interior obligation is
/// marked unresolved so the function stays `Unknown` (never `Safe`) instead of
/// emitting a false-positive `Leak` (`Unsafe`). An unhanded live `sbuf.data`
/// still reports `Leak`.
#[test]
fn refused_interior_move_out_to_out_param_does_not_promote_to_leak() {
    if !clang_available() {
        return;
    }
    let src = "\
struct sbuf {
    char *data;
    size_t size;
};
void sbuf_init(struct sbuf *s);
void sbuf_write(struct sbuf *s, const char *p, size_t n);
void sbuf_destroy(struct sbuf *s);
static int transfer_out(char **out_buf, size_t *out_size) {
    struct sbuf s;
    sbuf_init(&s);
    sbuf_write(&s, \"hi\", 2);
    *out_buf = s.data;
    *out_size = s.size;
    return 0;
}
static int real_interior_leak(void) {
    struct sbuf s;
    sbuf_init(&s);
    sbuf_write(&s, \"hi\", 2);
    return 0;
}";
    let extra_qv = r#"
module contract;

extern fn sbuf_init(s: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_interior_limited_init(s, data);
    ensures normal resource_return_none();
};

extern fn sbuf_write(s: ptr<mut, u8>, p: ptr<const, u8>, n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_interior_limited_owned(s, data);
    ensures normal resource_return_none();
};

extern fn sbuf_destroy(s: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_interior_limited_released(s, data);
    ensures normal resource_return_none();
};
"#;
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "interior_extra.qv".to_owned(),
        extra_qv.to_owned(),
    )]))
    .expect("interior contracts load");
    let source = format!("{SDS_PRELUDE}\n{src}\n");
    let run = |function: &str| {
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            function,
            &contracts,
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
        let summary = summary_of(&result)
            .expect("program summary")
            .functions
            .get(function)
            .unwrap_or_else(|| panic!("missing function `{function}`"));
        let kinds: Vec<String> = summary
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect();
        (summary.status, kinds)
    };
    let (out_status, out_kinds) = run("transfer_out");
    assert_eq!(out_status, AnalysisStatus::Unknown, "{out_kinds:?}");
    assert!(
        !out_kinds.iter().any(|k| k.contains("Leak")),
        "refused *out_buf = s.data must not emit false Leak: {out_kinds:?}"
    );
    let (leak_status, leak_kinds) = run("real_interior_leak");
    assert_eq!(leak_status, AnalysisStatus::Unsafe, "{leak_kinds:?}");
    assert!(
        leak_kinds.iter().any(|k| k.contains("Leak")),
        "unhanded interior allocation must still report Leak: {leak_kinds:?}"
    );
}

/// Regression for `out_chronicle/chronicle.c:639` (`flb_pack_msgpack_extract_log_key`):
/// setting a non-address-taken automatic scalar flag to a non-zero constant
/// (`log_key_found = 1`) before acquiring `out_buf` and `break`ing out of a
/// loop proves `out_buf live ⇒ log_key_found != 0`, so the post-loop
/// `if (log_key_found == 0) return -1;` exit cannot leak `out_buf`.
/// Negative controls ensure real leaks (flag reset to 0 after acquisition,
/// acquisition without setting the flag, or leaking on the non-zero path)
/// still report `Unsafe` (`Leak`).
#[test]
fn nonzero_scalar_flag_correlated_with_loop_break_acquisition_avoids_false_leak() {
    if !clang_available() {
        return;
    }
    let src = "\
static int extract_ok(int n, int match_at) {
    int i;
    int log_key_found = 0;
    flb_sds_t out_buf = 0;
    for (i = 0; i < n; i++) {
        if (i == match_at) {
            log_key_found = 1;
            out_buf = flb_sds_create_size(16);
            break;
        }
    }
    if (log_key_found == 0) {
        return -1;
    }
    if (out_buf == 0) {
        return -2;
    }
    flb_sds_destroy(out_buf);
    return 0;
}
static int extract_flag_reset_leaks(int n, int match_at) {
    int i;
    int log_key_found = 0;
    flb_sds_t out_buf = 0;
    for (i = 0; i < n; i++) {
        if (i == match_at) {
            log_key_found = 1;
            out_buf = flb_sds_create_size(16);
            log_key_found = 0;
            break;
        }
    }
    if (log_key_found == 0) {
        return -1;
    }
    if (out_buf == 0) {
        return -2;
    }
    flb_sds_destroy(out_buf);
    return 0;
}
static int extract_unset_flag_leaks(int n, int match_at) {
    int i;
    int log_key_found = 0;
    flb_sds_t out_buf = 0;
    for (i = 0; i < n; i++) {
        if (i == match_at) {
            out_buf = flb_sds_create_size(16);
            break;
        }
    }
    if (log_key_found == 0) {
        return -1;
    }
    if (out_buf == 0) {
        return -2;
    }
    flb_sds_destroy(out_buf);
    return 0;
}
static int extract_nonzero_path_leaks(int n, int match_at) {
    int i;
    int log_key_found = 0;
    flb_sds_t out_buf = 0;
    for (i = 0; i < n; i++) {
        if (i == match_at) {
            log_key_found = 1;
            out_buf = flb_sds_create_size(16);
            break;
        }
    }
    if (log_key_found == 0) {
        return -1;
    }
    if (out_buf == 0) {
        return -2;
    }
    return 0;
}";
    let (ok_status, ok_kinds) = analyze(src, "extract_ok");
    assert_ne!(ok_status, AnalysisStatus::Unsafe, "{ok_kinds:?}");
    assert!(
        !ok_kinds.iter().any(|k| k.contains("Leak")),
        "unreachable flag==0 exit must not report Leak: {ok_kinds:?}"
    );

    for leaky in [
        "extract_flag_reset_leaks",
        "extract_unset_flag_leaks",
        "extract_nonzero_path_leaks",
    ] {
        let (status, kinds) = analyze(src, leaky);
        assert_eq!(status, AnalysisStatus::Unsafe, "{leaky}: {kinds:?}");
        assert!(
            kinds.iter().any(|k| k.contains("Leak")),
            "{leaky} must still report Leak: {kinds:?}"
        );
    }
}

/// Regression for the non-monotone `MAX_ALIAS_TARGETS` widening loop on
/// `src/flb_json.c` (`json_append_escaped_string` shape): a loop with >8
/// distinct allocation sites feeding one variable must widen to Top once and
/// terminate instead of oscillating (`0 -> 1..8 -> clear -> 0`) forever.
#[test]
fn loop_widening_past_max_alias_targets_terminates_monotonically() {
    if !clang_available() {
        return;
    }
    let src = "\
static int ten_allocs_in_loop(int n, int kind) {
    int i;
    flb_sds_t s = 0;
    for (i = 0; i < n; i++) {
        if (kind == 0) { s = flb_sds_create_size(1); }
        else if (kind == 1) { s = flb_sds_create_size(2); }
        else if (kind == 2) { s = flb_sds_create_size(3); }
        else if (kind == 3) { s = flb_sds_create_size(4); }
        else if (kind == 4) { s = flb_sds_create_size(5); }
        else if (kind == 5) { s = flb_sds_create_size(6); }
        else if (kind == 6) { s = flb_sds_create_size(7); }
        else if (kind == 7) { s = flb_sds_create_size(8); }
        else if (kind == 8) { s = flb_sds_create_size(9); }
        else { s = flb_sds_create_size(10); }
        if (s != 0) { flb_sds_destroy(s); s = 0; }
    }
    return 0;
}";
    let (status, kinds) = analyze(src, "ten_allocs_in_loop");
    assert_ne!(status, AnalysisStatus::Safe, "{kinds:?}");
}

/// Regression for Class A (`flb_aws_credentials_destroy`,
/// `flb_decompression_context_destroy`, `flb_ml_destroy`,
/// `flb_ml_parser_destroy`) and Class C (`return header + 1;` in `flb_mp.c`):
/// 1. A declared struct destructor (`resource_released`) called on an owner
///    with live `field_links` stays fail-closed `Unknown` (never `Safe`)
///    without promoting its linked fields into a false-positive `Leak`.
/// 2. Raw `flb_free` on an owner with live `field_links` still reports `Leak`.
/// 3. Returning `header + 1` refuses as `Unsupported` (`Unknown`, never `Safe`)
///    and withdraws `header` instead of accusing `Leak`.
#[test]
fn declared_struct_destructor_and_offset_return_stay_unknown_while_raw_free_still_leaks() {
    if !clang_available() {
        return;
    }
    let src = "\
struct creds {
    flb_sds_t access_key;
    flb_sds_t secret_key;
};
struct hdr {
    unsigned long long size;
};
void *xcalloc(size_t n, size_t sz);
void flb_free(void *p);
void creds_destroy(struct creds *c);
static struct creds *create_creds_ok(void) {
    struct creds *c = xcalloc(1, sizeof(struct creds));
    if (!c) { return 0; }
    c->access_key = flb_sds_create_size(16);
    if (!c->access_key) {
        creds_destroy(c);
        return 0;
    }
    c->secret_key = flb_sds_create_size(16);
    if (!c->secret_key) {
        creds_destroy(c);
        return 0;
    }
    return c;
}
static struct creds *create_creds_raw_free_leaks(void) {
    struct creds *c = xcalloc(1, sizeof(struct creds));
    if (!c) { return 0; }
    c->access_key = flb_sds_create_size(16);
    if (!c->access_key) {
        flb_free(c);
        return 0;
    }
    c->secret_key = flb_sds_create_size(16);
    if (!c->secret_key) {
        flb_free(c);
        return 0;
    }
    return c;
}
static void *pool_alloc_offset(size_t n) {
    struct hdr *h = xcalloc(1, sizeof(struct hdr) + n);
    if (!h) { return 0; }
    return h + 1;
}
typedef char *cfl_sds_t;
static flb_sds_t cast_return_encoded(void) {
    cfl_sds_t encoded = flb_sds_create_size(16);
    if (!encoded) { return 0; }
    return (flb_sds_t) encoded;
}";
    let extra_qv = r#"
module contract;

extern fn xcalloc(n: usize, sz: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_borrowed(sz);
    ensures normal resource_return_owned(nullable);
};

extern fn flb_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn creds_destroy(c: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(c, nullable);
    ensures normal resource_return_none();
};
"#;
    let sds_qv = include_str!(
        "../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/sds_lifetime.qv"
    );
    let contracts = load_resource_contract_sources(&BTreeMap::from([
        ("sds_lifetime.qv".to_owned(), sds_qv.to_owned()),
        (
            "inout_realloc_extra.qv".to_owned(),
            EXTRA_CONTRACTS.to_owned(),
        ),
        ("class_ac_extra.qv".to_owned(), extra_qv.to_owned()),
    ]))
    .expect("contracts load");
    let source = format!("{SDS_PRELUDE}\n{src}\n");
    let run = |function: &str| {
        let result = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            function,
            &contracts,
        )
        .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
        let summary = summary_of(&result)
            .expect("program summary")
            .functions
            .get(function)
            .unwrap_or_else(|| panic!("missing function `{function}`"));
        let kinds: Vec<String> = summary
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect();
        (summary.status, kinds)
    };

    let (ok_status, ok_kinds) = run("create_creds_ok");
    assert_eq!(ok_status, AnalysisStatus::Unknown, "{ok_kinds:?}");
    assert!(
        !ok_kinds.iter().any(|k| k.contains("Leak")),
        "declared struct destructor must not emit false child Leak: {ok_kinds:?}"
    );

    let (raw_status, raw_kinds) = run("create_creds_raw_free_leaks");
    assert_eq!(raw_status, AnalysisStatus::Unsafe, "{raw_kinds:?}");
    assert!(
        raw_kinds.iter().any(|k| k.contains("Leak")),
        "raw flb_free with live field_links must still report Leak: {raw_kinds:?}"
    );

    let (off_status, off_kinds) = run("pool_alloc_offset");
    assert_eq!(off_status, AnalysisStatus::Unknown, "{off_kinds:?}");
    assert!(
        !off_kinds.iter().any(|k| k.contains("Leak")),
        "offset return `h + 1` must stay Unknown without false Leak: {off_kinds:?}"
    );

    let (cast_status, cast_kinds) = run("cast_return_encoded");
    assert_eq!(cast_status, AnalysisStatus::Unknown, "{cast_kinds:?}");
    assert!(
        !cast_kinds.iter().any(|k| k.contains("Leak")),
        "typedef-cast return `(flb_sds_t) encoded` must stay Unknown without false Leak: {cast_kinds:?}"
    );
}
