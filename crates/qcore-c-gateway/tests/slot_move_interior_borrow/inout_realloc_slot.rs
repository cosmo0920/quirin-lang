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
