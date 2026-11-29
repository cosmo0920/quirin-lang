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

//! W44-CALLEE-NO-CORPUS-BODY — controls for the declarations this card adds
//! for callees with no body in any analysed unit: the libc sections
//! appended to `libc/{stdlib,threads,unistd,time,stdio}.qv`
//! (quirin-provider-libc), `fluent_bit/scalar_helpers.qv` and the
//! `flb_time_get` section of `fluent_bit/time.qv` (quirin-provider-fluent-bit);
//! report `docs/reports/w44-callee-no-corpus-body/README.md`.
//!
//! Each declaration is loaded from its production module and exercised on
//! the call shape of its measured sites (accepting), on misuse its mode must
//! refuse or accuse (an interior or borrowed result released, a stream used
//! after `fclose`), and without the card's sections (refused at the
//! uncontracted call again).
//!
//! Windows (LLP64): size types are `__SIZE_TYPE__`/`__PTRDIFF_TYPE__`,
//! `pread`'s `off_t` is spelled `long long` (the declaration's `i64`), and no
//! plain `long` stands at a contract position.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::text::normalize_newlines;
use super::{Row, clang_available, summary_of};

const SECTION: &str = "// # Card W44-CALLEE-NO-CORPUS-BODY";

const LIBC: [(&str, &str); 6] = [
    (
        "libc/memory.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/memory.qv"),
    ),
    (
        "libc/stdlib.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"),
    ),
    (
        "libc/threads.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/threads.qv"),
    ),
    (
        "libc/unistd.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/unistd.qv"),
    ),
    (
        "libc/time.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/time.qv"),
    ),
    (
        "libc/stdio.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/stdio.qv"),
    ),
];

const FLB_HELPERS: &str = include_str!(
    "../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/scalar_helpers.qv"
);
const FLB_TIME: &str =
    include_str!("../../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/time.qv");

/// The prototypes as the audited host's headers and Fluent Bit 046accf6's
/// `include/fluent-bit/*.h` spell them.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ssize_t;
typedef __INT64_TYPE__ int64_t;
typedef struct _IO_FILE FILE;
typedef struct cnd_s cnd_t;
struct tm { int tm_sec; int tm_min; int tm_hour; };
struct mk_list { struct mk_list *prev; struct mk_list *next; };
struct flb_time { long long sec; long long nsec; };
struct ins { int id; struct mk_list properties; struct mk_list net_properties; };
void *malloc(size_t size);
void free(void *ptr);
int strncasecmp(const char *s1, const char *s2, size_t n);
size_t strspn(const char *s, const char *accept);
double atof(const char *nptr);
int rand(void);
int cnd_signal(cnd_t *cond);
int cnd_broadcast(cnd_t *cond);
ssize_t pread(int fd, void *buf, size_t nbytes, long long offset);
int isatty(int fd);
int chdir(const char *path);
int setegid(unsigned int gid);
int seteuid(unsigned int uid);
char *strptime(const char *__restrict s, const char *__restrict fmt, struct tm *tp);
FILE *fopen(const char *__restrict filename, const char *__restrict modes);
int fclose(FILE *stream);
char *fgets(char *__restrict s, int n, FILE *__restrict stream);
int feof(FILE *stream);
void flb_kv_init(struct mk_list *list);
int flb_utils_bool(const char *val);
int64_t flb_utils_size_to_bytes(const char *size);
int flb_utils_time_to_seconds(const char *time);
void flb_utils_bytes_to_human_readable_size(size_t bytes, char *out_buf, size_t size);
int flb_log_get_level_str(char *str);
int flb_mp_count(const void *data, size_t bytes);
int flb_random_bytes(unsigned char *buf, int len);
int flb_time_get(struct flb_time *tm);
";

/// The production modules, or each cut before this card's section (the
/// whole new Fluent Bit module is the card's, so it is left out).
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
    sources.insert("fluent_bit/time.qv".to_owned(), cut(FLB_TIME));
    if with_card {
        sources.insert(
            "fluent_bit/scalar_helpers.qv".to_owned(),
            normalize_newlines(FLB_HELPERS),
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
const ACCEPTING: [(&str, &str); 12] = [
    (
        "strncasecmp (prop_key_check, mk_rconf_read)",
        "int a(const char *key, const char *kv) { if (strncasecmp(key, kv, 4) == 0) { return 1; } return 0; }",
    ),
    (
        "strspn, atof, rand",
        "int a(const char *s) { double d; d = atof(s); if (strspn(s, \"0123456789\") > 2) { return rand(); } return (int) d; }",
    ),
    (
        "cnd_signal and cnd_broadcast (rd_kafka_timers_interrupt)",
        "void a(cnd_t *c, int all) { if (all) { cnd_broadcast(c); } else { cnd_signal(c); } }",
    ),
    (
        "pread (tls_pread)",
        "ssize_t a(int fd, void *buf, size_t count, long long offset) { return pread(fd, buf, count, offset); }",
    ),
    (
        "isatty, chdir, setegid, seteuid (Monkey)",
        "int a(unsigned int g, unsigned int u) { if (isatty(1)) { return 1; } if (chdir(\"/\") != 0) { return -1; } \
         if (setegid(g) != 0) { return -1; } return seteuid(u); }",
    ),
    (
        "strptime (mk_utils_gmt2utime)",
        "int a(const char *date) { struct tm t; if (!strptime(date, \"%a, %d %b %Y %H:%M:%S GMT\", &t)) { return -1; } return t.tm_sec; }",
    ),
    (
        "fgets and feof on an opened stream (mk_rconf_read)",
        "int a(const char *path) { FILE *f; char buf[64]; int n = 0; f = fopen(path, \"r\"); if (!f) { return -1; } \
         while (fgets(buf, 64, f)) { n++; } if (!feof(f)) { n = -1; } fclose(f); return n; }",
    ),
    (
        "flb_kv_init on members (flb_output_new)",
        "void a(struct ins *ins) { flb_kv_init(&ins->properties); flb_kv_init(&ins->net_properties); }",
    ),
    (
        "flb_utils parsers and flb_log_get_level_str (flb_output_set_property)",
        "int a(const char *v, char *lvl) { if (flb_utils_bool(v) == 0) { return 0; } \
         if (flb_utils_size_to_bytes(v) < 0) { return -1; } \
         if (flb_log_get_level_str(lvl) < 0) { return -1; } return flb_utils_time_to_seconds(v); }",
    ),
    (
        "flb_utils_bytes_to_human_readable_size (flb_engine_start)",
        "void a(size_t limit) { char tmp[32]; flb_utils_bytes_to_human_readable_size(limit, tmp, sizeof(tmp) - 1); }",
    ),
    (
        "flb_mp_count (get_input_chunk_record_count)",
        "int a(const char *buf, size_t size) { return flb_mp_count(buf, size); }",
    ),
    (
        "flb_random_bytes and flb_time_get (random_uniform, generate_chunk_name)",
        "int a(void) { unsigned int v; struct flb_time tm; if (flb_random_bytes((unsigned char *) &v, sizeof(v)) != 0) { return -1; } \
         flb_time_get(&tm); return (int) v; }",
    ),
];

#[test]
fn w44_every_declared_call_shape_is_safe() {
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
fn w44_without_the_card_every_call_shape_is_refused_at_an_uncontracted_call() {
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
fn w44_an_interior_or_alias_result_is_never_released() {
    if !clang_available() {
        return;
    }
    // `strptime`'s result points into its first argument and `fgets`'s is
    // its first argument: releasing either is never Safe (an invalid-release
    // candidate or a refusal, never an upstream claim).
    let bodies = [
        "void u(char *date) { struct tm t; char *end; end = strptime(date, \"%Y\", &t); if (end) { free(end); } }",
        "void u(FILE *f) { char buf[8]; char *line; line = fgets(buf, 8, f); if (line) { free(line); } }",
    ];
    let production = contracts(true);
    for body in bodies {
        let row = row_in(&production, body, "u");
        assert!(!row.safe(), "{body}: {row:?}");
    }
}

#[test]
fn w44_a_stream_is_not_read_after_it_is_closed() {
    if !clang_available() {
        return;
    }
    let production = contracts(true);
    for call in ["fgets(buf, 8, f)", "feof(f)"] {
        let body = format!(
            "void u(const char *p) {{ FILE *f; char buf[8]; f = fopen(p, \"r\"); if (!f) {{ return; }} fclose(f); {call}; }}"
        );
        let row = row_in(&production, &body, "u");
        assert!(!row.safe(), "{call}: {row:?}");
    }
}

#[test]
fn w44_a_borrowed_position_releases_nothing() {
    if !clang_available() {
        return;
    }
    // An owned buffer handed only to a borrowing callee still leaks.
    let bodies = [
        "void l(int fd) { char *b; b = malloc(16); if (!b) { return; } pread(fd, b, 16, 0); }",
        "void l(size_t n) { char *b; b = malloc(16); if (!b) { return; } flb_utils_bytes_to_human_readable_size(n, b, 16); }",
        "void l(void) { unsigned char *b; b = malloc(16); if (!b) { return; } flb_random_bytes(b, 16); }",
    ];
    let production = contracts(true);
    for body in bodies {
        let row = row_in(&production, body, "l");
        assert_eq!(row.status, AnalysisStatus::Unsafe, "{body}: {row:?}");
        assert_eq!(row.leaks(), 1, "{body}: {row:?}");
    }
}
