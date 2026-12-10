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

//! W44-CALLEE-REMAINDER — controls for the declarations this card adds for
//! callees with no body in any analysed unit: the sections appended to
//! `libc/{stdlib,unistd}.qv` (quirin-provider-libc) and
//! `fluent_bit/scalar_helpers.qv` (quirin-provider-fluent-bit), and the new
//! `cmetrics/prometheus_remote_write.qv` (quirin-provider-cmetrics); report
//! `docs/reports/w44-callee-remainder/README.md`.
//!
//! Each declaration is loaded from its production module and exercised on
//! the call shape of its measured sites (accepting), on misuse its mode must
//! refuse or accuse (a no-custody result released, an unpacked message
//! leaked or released twice, an owned buffer left behind a borrowed
//! position), and without the card's sections (refused at the uncontracted
//! call again).
//!
//! Windows (LLP64): size types are `__SIZE_TYPE__`, `labs` is spelled with
//! `long long` (the declaration's `i64`), and no plain `long` stands at a
//! contract position.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::text::normalize_newlines;
use super::{Row, clang_available, summary_of};

const SECTION: &str = "// # Card W44-CALLEE-REMAINDER";

const LIBC: [(&str, &str); 3] = [
    (
        "libc/memory.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/memory.qv"),
    ),
    (
        "libc/stdlib.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"),
    ),
    (
        "libc/unistd.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/unistd.qv"),
    ),
];

const FLB_HELPERS: &str = include_str!(
    "../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/scalar_helpers.qv"
);
const CMT_PROMETHEUS: &str = include_str!(
    "../../../../providers/quirin-provider-cmetrics/contracts/cmetrics/prometheus_remote_write.qv"
);

/// The prototypes as the audited host's headers, Fluent Bit 046accf6's
/// `include/fluent-bit/*.h` and CMetrics' generated
/// `prometheus_remote_write/*.pb-c.h` spell them (a message type reduced
/// to two fields).
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
struct mk_list { struct mk_list *prev; struct mk_list *next; };
struct utsname { char sysname[65]; char release[65]; };
struct passwd { char *pw_name; unsigned int pw_uid; };
struct flb_ring_buffer;
struct rb_owner { struct flb_ring_buffer *rb; };
struct flb_router_chunk_context { void *chunk_cobj; void *log_encoder; void *log_decoder; };
struct flb_net_dns { struct mk_list lookups; struct mk_list lookups_drop; };
struct flb_net_setup { int keepalive; char *dns_mode; };
struct hs { int id; struct flb_net_setup net_setup; };
struct flb_tls;
struct flb_config;
struct pm { int type; char *name; };
struct pm_alloc;
struct meta_entry { struct pm data; struct mk_list _head; };
void *malloc(size_t size);
void free(void *ptr);
long long labs(long long x);
char *getenv(const char *name);
int backtrace(void **array, int size);
int getentropy(void *buffer, size_t length);
int uname(struct utsname *name);
struct passwd *getpwnam(const char *name);
void flb_ring_buffer_mark_flushed(struct flb_ring_buffer *rb);
int flb_router_chunk_context_init(struct flb_router_chunk_context *context);
void flb_net_ctx_init(struct flb_net_dns *dns_ctx);
void flb_net_setup_init(struct flb_net_setup *net);
int flb_tls_set_verify_hostname(struct flb_tls *tls, int verify_hostname);
int flb_pack_init(struct flb_config *config);
int flb_http_server_property_is_allowed(const char *property_name);
const char *flb_plugin_alias_get(int plugin_type, const char *alias_name, size_t alias_name_length);
void prometheus__label__init(struct pm *message);
void prometheus__time_series__init(struct pm *message);
void prometheus__metric_metadata__init(struct pm *message);
void prometheus__sample__init(struct pm *message);
void prometheus__write_request__init(struct pm *message);
size_t prometheus__write_request__get_packed_size(const struct pm *message);
size_t prometheus__write_request__pack(const struct pm *message, unsigned char *out);
struct pm *prometheus__write_request__unpack(struct pm_alloc *allocator, size_t len, const unsigned char *data);
void prometheus__write_request__free_unpacked(struct pm *message, struct pm_alloc *allocator);
";

/// The production modules, or each cut before this card's section (the
/// whole new CMetrics module is the card's, so it is left out).
fn contracts(with_card: bool) -> ResourceContracts {
    let cut = |text: &str| -> String {
        let text = normalize_newlines(text);
        if with_card {
            return text;
        }
        match text.find(SECTION) {
            Some(start) => text[..start].to_owned(),
            None => text,
        }
    };
    let mut sources: BTreeMap<String, String> = LIBC
        .iter()
        .map(|(path, text)| ((*path).to_owned(), cut(text)))
        .collect();
    sources.insert("fluent_bit/scalar_helpers.qv".to_owned(), cut(FLB_HELPERS));
    if with_card {
        sources.insert(
            "cmetrics/prometheus_remote_write.qv".to_owned(),
            normalize_newlines(CMT_PROMETHEUS),
        );
    }
    load_resource_contract_sources(&sources)
        .unwrap_or_else(|error| panic!("production contract text rejected: {error}"))
}

fn row_in(contracts: &ResourceContracts, body: &str, entry: &str) -> Row {
    let source = format!("{PRELUDE}\n{body}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = summary_of(&outcome).unwrap_or_else(|| panic!("no summary: {outcome:?}"));
    let function = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"));
    Row {
        status: function.status,
        kinds: function
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

/// One body per measured call shape (entry `a`), written as the audited
/// callers write it.
const ACCEPTING: [(&str, &str); 13] = [
    (
        "labs (schedule_request_promote)",
        "long long a(long long passed, long long timeout) { return labs(passed - timeout); }",
    ),
    (
        "getenv (flb_engine_start, flb_supervisor)",
        "int a(void) { char *v; v = getenv(\"FLB_DEV_RB_MS\"); if (v == 0) { return 0; } return v[0]; }",
    ),
    (
        "backtrace (mk_utils_stacktrace)",
        "int a(void) { void *arr[10]; return backtrace(arr, 10); }",
    ),
    (
        "getentropy (rd_rand_bytes)",
        "int a(unsigned char *buf, unsigned int num) { if (getentropy(buf, (size_t) num) == 0) { return 1; } return 0; }",
    ),
    (
        "uname (mk_kernel_version)",
        "int a(void) { struct utsname uts; if (uname(&uts) == -1) { return -1; } return 0; }",
    ),
    (
        "getpwnam (mk_user_set_uidgid)",
        "int a(const char *user) { struct passwd *usr; if ((usr = getpwnam(user)) == 0) { return -1; } return (int) usr->pw_uid; }",
    ),
    (
        "flb_ring_buffer_mark_flushed on a member (flb_input_chunk)",
        "void a(struct rb_owner *ins) { if (ins->rb) { flb_ring_buffer_mark_flushed(ins->rb); } }",
    ),
    (
        "flb_router_chunk_context_init on a stack context (flb_task, flb_input_log)",
        "int a(void) { struct flb_router_chunk_context c; if (flb_router_chunk_context_init(&c) != 0) { return -1; } return 0; }",
    ),
    (
        "flb_net_ctx_init and flb_net_setup_init (flb_engine_start, flb_hs_create)",
        "void a(struct hs *hs) { struct flb_net_dns dns_ctx; flb_net_ctx_init(&dns_ctx); flb_net_setup_init(&hs->net_setup); }",
    ),
    (
        "flb_tls_set_verify_hostname and flb_pack_init (flb_output_init_all, flb_engine_start)",
        "int a(struct flb_tls *tls, struct flb_config *config) { if (flb_tls_set_verify_hostname(tls, 1) != 0) { return -1; } \
         return flb_pack_init(config); }",
    ),
    (
        "flb_http_server_property_is_allowed and flb_plugin_alias_get (flb_output_set_property, flb_output_new)",
        "int a(const char *k, const char *name, size_t len) { const char *target; if (flb_http_server_property_is_allowed(k) == 0) { return 0; } \
         target = flb_plugin_alias_get(2, name, len); if (target != 0) { return 1; } return 2; }",
    ),
    (
        "the five generated __init and the write request's pack (cmt_encode_prometheus_remote_write)",
        "size_t a(struct pm *label, struct pm *ts, struct pm *meta, struct pm *sample, struct pm *w, unsigned char *out) { size_t n; \
         prometheus__label__init(label); prometheus__time_series__init(ts); prometheus__metric_metadata__init(meta); \
         prometheus__sample__init(sample); prometheus__write_request__init(w); \
         n = prometheus__write_request__get_packed_size(w); if (out != 0) { prometheus__write_request__pack(w, out); } return n; }",
    ),
    (
        "unpack then free_unpacked (cmt_decode_prometheus_remote_write_create)",
        "int a(struct pm_alloc *alloc, const unsigned char *buf, size_t n, int fail) { struct pm *w; \
         w = prometheus__write_request__unpack(alloc, n, buf); if (w == 0) { return -1; } \
         if (fail) { prometheus__write_request__free_unpacked(w, alloc); return -2; } \
         prometheus__write_request__free_unpacked(w, alloc); return 0; }",
    ),
];

#[test]
fn w44r_every_declared_call_shape_is_safe() {
    if !clang_available() {
        return;
    }
    let production = contracts(true);
    for (name, body) in ACCEPTING {
        let row = row_in(&production, body, "a");
        assert!(row.safe(), "{name}: expected Safe, got {row:?}");
    }
}

#[test]
fn w44r_without_the_card_every_call_shape_is_refused_at_an_uncontracted_call() {
    if !clang_available() {
        return;
    }
    let bare = contracts(false);
    for (name, body) in ACCEPTING {
        let row = row_in(&bare, body, "a");
        assert!(!row.safe(), "{name}: must not be Safe without the card");
        assert!(
            row.mentions("uncontracted"),
            "{name}: expected an uncontracted call, got {row:?}"
        );
    }
}

#[test]
fn w44r_a_no_custody_result_is_never_released() {
    if !clang_available() {
        return;
    }
    // `getenv`, `getpwnam` and `flb_plugin_alias_get` return storage the
    // caller does not own: releasing it is never Safe (a candidate or a
    // refusal, never an upstream claim).
    let bodies = [
        "void u(void) { char *v; v = getenv(\"HOME\"); if (v) { free(v); } }",
        "void u(const char *n) { struct passwd *p; p = getpwnam(n); if (p) { free(p); } }",
        "void u(const char *n, size_t l) { const char *t; t = flb_plugin_alias_get(1, n, l); if (t) { free((void *) t); } }",
    ];
    let production = contracts(true);
    for body in bodies {
        let row = row_in(&production, body, "u");
        assert!(!row.safe(), "{body}: {row:?}");
    }
}

#[test]
fn w44r_an_unpacked_message_is_released_exactly_once() {
    if !clang_available() {
        return;
    }
    let production = contracts(true);
    let leak = "void l(struct pm_alloc *a, const unsigned char *b, size_t n) { struct pm *w; \
                w = prometheus__write_request__unpack(a, n, b); if (w == 0) { return; } }";
    let row = row_in(&production, leak, "l");
    assert_eq!(row.status, AnalysisStatus::Unsafe, "unpack leaked: {row:?}");
    assert_eq!(row.leaks(), 1, "unpack leaked: {row:?}");
    let twice = "void d(struct pm_alloc *a, const unsigned char *b, size_t n) { struct pm *w; \
                 w = prometheus__write_request__unpack(a, n, b); if (w == 0) { return; } \
                 prometheus__write_request__free_unpacked(w, a); prometheus__write_request__free_unpacked(w, a); }";
    let row = row_in(&production, twice, "d");
    assert!(!row.safe(), "free_unpacked twice: {row:?}");
}

#[test]
fn w44r_a_borrowed_position_releases_nothing() {
    if !clang_available() {
        return;
    }
    // An owned buffer handed only to a borrowing callee still leaks.
    let bodies = [
        "void l(void) { unsigned char *b; b = malloc(16); if (!b) { return; } getentropy(b, 16); }",
        "void l(void) { struct flb_net_setup *s; s = malloc(sizeof(*s)); if (!s) { return; } flb_net_setup_init(s); }",
        "void l(const struct pm *w) { unsigned char *b; b = malloc(64); if (!b) { return; } prometheus__write_request__pack(w, b); }",
        // `pack_metric_metadata`'s error arm: `__init` on the embedded
        // message neither frees nor retains the entry around it.
        "void l(void) { struct meta_entry *e; e = malloc(sizeof(*e)); if (!e) { return; } prometheus__metric_metadata__init(&e->data); }",
    ];
    let production = contracts(true);
    for body in bodies {
        let row = row_in(&production, body, "l");
        assert_eq!(row.status, AnalysisStatus::Unsafe, "{body}: {row:?}");
        assert_eq!(row.leaks(), 1, "{body}: {row:?}");
    }
}
