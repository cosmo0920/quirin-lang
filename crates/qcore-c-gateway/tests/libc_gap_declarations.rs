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

//! Card LIBC-GAP-DECLARATIONS: controls for the 23 `quirin-provider-libc`
//! declarations this card adds (`docs/reports/libc-gap-declarations/`).
//!
//! No route changes. The tests load the production modules byte for byte and
//! analyse C units that include the audited host's own glibc headers, so each
//! declaration is also compared with the prototype the units see (contract
//! specification C04.1, card LOADER-ABI). They check, per declaration:
//!
//! * **agreement and admission:** a call that passes its actuals through is
//!   `Safe` with no diagnostic, so the declaration is in force and was not
//!   withdrawn;
//! * **withdrawal:** without the card's module texts the same calls keep the
//!   `call to uncontracted function` refusal;
//! * **refusing:** a use after release of a tracked stream or descriptor is a
//!   candidate; a release of `pthread_getspecific`'s result or of `strcat`'s
//!   alias is never `Safe`; a heap or caller pointer handed to
//!   `pthread_setspecific` is `retention-undecided`; a `getpwnam_r` buffer
//!   released while its record lives is `retention-released-while-held`.
//!
//! A `Safe` here is `Safe` over the libc assumptions and promotes nothing.
//!
//! The units include glibc's own headers (`<pwd.h>`, `<sys/mman.h>`,
//! `<sys/random.h>`, ...) and the declarations are audited against glibc, so
//! the target is GNU/Linux; elsewhere the headers do not exist.
#![cfg(all(target_os = "linux", target_env = "gnu"))]

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::verdict::is_retention_hold;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// Card STD-MODULES-LIBC-CONTRACTS: the standard modules' libc calls.
#[path = "libc_gap_declarations/std_modules_libc.rs"]
mod std_modules_libc;

const MODULES: &[(&str, &str)] = &[
    (
        "libc/math.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/math.qv"),
    ),
    (
        "libc/memory.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv"),
    ),
    (
        "libc/process.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/process.qv"),
    ),
    (
        "libc/socket.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/socket.qv"),
    ),
    (
        "libc/stdio.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/stdio.qv"),
    ),
    (
        "libc/stdlib.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"),
    ),
    (
        "libc/sys_stat.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/sys_stat.qv"),
    ),
    (
        "libc/threads.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/threads.qv"),
    ),
    (
        "libc/unistd.qv",
        include_str!("../../../providers/quirin-provider-libc/contracts/libc/unistd.qv"),
    ),
];

/// The section marker each module's card section starts with.
const SECTION: &str = "// ## Card LIBC-GAP-DECLARATIONS";

/// The 23 names this card declares.
const DECLARED: [&str; 23] = [
    "abs",
    "chmod",
    "chown",
    "fread",
    "ftruncate",
    "getgrnam_r",
    "getpwnam_r",
    "getrandom",
    "lseek",
    "msync",
    "poll",
    "posix_fallocate",
    "pthread_cancel",
    "pthread_getspecific",
    "pthread_setspecific",
    "readlink",
    "sendmsg",
    "shutdown",
    "sigdelset",
    "sqrt",
    "strcat",
    "tolower",
    "toupper",
];

/// The production modules, or (`with_card == false`) the same modules with
/// this card's section cut off: the base the declarations were added to.
fn contracts(with_card: bool) -> ResourceContracts {
    let files: BTreeMap<String, String> = MODULES
        .iter()
        .map(|(name, text)| {
            let text = if with_card {
                (*text).to_owned()
            } else {
                strip_card_section(text)
            };
            ((*name).to_owned(), text)
        })
        .collect();
    load_resource_contract_sources(&files).expect("the libc modules load")
}

/// `text` without this card's section (each module's last section).
fn strip_card_section(text: &str) -> String {
    match text.find(SECTION) {
        Some(at) => text[..at].trim_end().to_owned() + "\n",
        None => text.to_owned(),
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent LIBC-GAP-DECLARATIONS test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Row {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
}

impl Row {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe && self.diagnostics.is_empty()
    }
    fn has(&self, key: &str) -> bool {
        self.diagnostics.iter().any(|d| d.contains(key))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

/// The glibc headers the audited units include, under `_GNU_SOURCE` as
/// Monkey and librdkafka define it.
// The target is `cfg(all(target_os = "linux", target_env = "gnu"))` only, so
// these glibc headers are never read on Windows: llp64-scan: allow
const HEADERS: &str = "\
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <ctype.h>
#include <fcntl.h>
#include <grp.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <pwd.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <unistd.h>
pthread_key_t key;
";

/// Card FQ-41: every row of the unit `HEADERS + source` under the production
/// modules, each reported to `verdict_lock_matches`'s replay (a no-op
/// elsewhere) in name order.
fn rows_locked(source: &str) -> BTreeMap<String, Row> {
    let rows = rows(source, &contracts(true));
    for row in rows.values() {
        let verdict = match row.status {
            AnalysisStatus::Safe => "Safe",
            AnalysisStatus::Unsafe => "Unsafe",
            AnalysisStatus::Unknown => "Unknown",
            AnalysisStatus::Pending => "Pending",
        };
        let mut keys = row.diagnostics.clone();
        keys.sort();
        keys.dedup();
        verdict_lock::record_running_case(&format!("{HEADERS}\n{source}\n"), verdict, keys);
    }
    rows
}

/// Card FQ-41: `Pending` exactly when every leaf is a named retention hold
/// (rule 12t amended), `Unknown` otherwise.
fn held_status(row: &Row) -> AnalysisStatus {
    if !row.diagnostics.is_empty() && row.diagnostics.iter().all(|d| is_retention_hold(d)) {
        AnalysisStatus::Pending
    } else {
        AnalysisStatus::Unknown
    }
}

/// Every row of the unit `HEADERS + source`, keyed by function.
fn rows(source: &str, environment: &ResourceContracts) -> BTreeMap<String, Row> {
    let text = format!("{HEADERS}\n{source}\n");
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
        environment,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}"));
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
                    diagnostics: row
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

/// One pass-through caller per declaration: each must be `Safe` with the
/// card's declarations. The `get*nam_r` buffer is the caller's (an unrebound
/// formal), which outlives the frame's record (rule 12t); a local array there
/// is `retention-undecided`, which the last test pins.
const PASS_THROUGH: &str = "\
int c_tolower(int c) { return tolower(c); }
int c_toupper(int c) { return toupper(c); }
int c_abs(int c) { return abs(c); }
double c_sqrt(double c) { return sqrt(c); }
char *c_strcat(char *d, const char *s) { return strcat(d, s); }
int c_sigdelset(sigset_t *s) { return sigdelset(s, SIGPIPE); }
int c_pthread_cancel(pthread_t t) { return pthread_cancel(t); }
void *c_pthread_getspecific(void) { return pthread_getspecific(key); }
int c_pthread_setspecific(void) { return pthread_setspecific(key, \"static\"); }
size_t c_fread(void *b, FILE *f) { return fread(b, 1, 4, f); }
off_t c_lseek(int fd) { return lseek(fd, 0, SEEK_SET); }
int c_ftruncate(int fd, off_t n) { return ftruncate(fd, n); }
int c_posix_fallocate(int fd, off_t n) { return posix_fallocate(fd, 0, n); }
ssize_t c_readlink(const char *p, char *b, size_t n) { return readlink(p, b, n); }
int c_chown(const char *p, uid_t u, gid_t g) { return chown(p, u, g); }
int c_chmod(const char *p, mode_t m) { return chmod(p, m); }
int c_msync(void *a, size_t n) { return msync(a, n, MS_SYNC); }
ssize_t c_getrandom(void *b, size_t n) { return getrandom(b, n, 0); }
int c_shutdown(int fd) { return shutdown(fd, SHUT_RDWR); }
ssize_t c_sendmsg(int fd, const struct msghdr *m) { return sendmsg(fd, m, 0); }
int c_poll(struct pollfd *f, nfds_t n) { return poll(f, n, 0); }
int c_getpwnam_r(const char *u, char *buf, size_t n) {
    struct passwd pw; struct passwd *res = NULL;
    return getpwnam_r(u, &pw, buf, n, &res);
}
int c_getgrnam_r(const char *g, char *buf, size_t n) {
    struct group gr; struct group *res = NULL;
    return getgrnam_r(g, &gr, buf, n, &res);
}
";

/// The pass-through function that exercises `name`.
fn caller_of(name: &str) -> String {
    format!("c_{name}")
}

#[test]
fn every_declaration_agrees_with_glibc_and_admits_its_pass_through_caller() {
    if !clang_available() {
        return;
    }
    let rows = rows_locked(PASS_THROUGH);
    for name in DECLARED {
        let row = &rows[&caller_of(name)];
        assert!(row.safe(), "{name}: {row:?}");
    }
}

#[test]
fn without_the_card_every_pass_through_call_stays_uncontracted() {
    if !clang_available() {
        return;
    }
    let rows = rows(PASS_THROUGH, &contracts(false));
    for name in DECLARED {
        let row = &rows[&caller_of(name)];
        assert_eq!(row.status, AnalysisStatus::Unknown, "{name}: {row:?}");
        assert!(
            row.has(&format!("call to uncontracted function `{name}`")),
            "{name}: {row:?}"
        );
    }
}

#[test]
fn the_module_index_names_exactly_the_cards_declarations() {
    let mut names: Vec<String> = MODULES
        .iter()
        .filter_map(|(_, text)| text.find(SECTION).map(|at| &text[at..]))
        // Card CURRENT-CONTEXT-NEW-TRIAGE (D3) appends its own section after
        // this card's in `threads.qv`, and card W44-CALLEE-NO-CORPUS-BODY its
        // own after this card's in five modules; neither is this card's.
        .map(|section| {
            section
                .split("// ## Card CURRENT-CONTEXT-NEW-TRIAGE")
                .next()
                .unwrap_or_default()
                .split("// # Card W44-CALLEE-NO-CORPUS-BODY")
                .next()
                .unwrap_or_default()
                // Card W43-LIBC-ABI-READER-SHAPES appends its own section
                // after this card's in `socket.qv`.
                .split(READER_SHAPES_SECTION)
                .next()
                .unwrap_or_default()
                // `math.qv` declares the `isfinite`/`isnan` builtins after
                // this card's `sqrt`.
                .split("// `__builtin_isfinite`:")
                .next()
                .unwrap_or_default()
                // `process.qv` declares `waitpid` and `kill` after this
                // card's `getgrnam_r`.
                .split("// ## Card G5:")
                .next()
                .unwrap_or_default()
        })
        .flat_map(|section| {
            section
                .lines()
                .filter_map(|line| line.strip_prefix("extern fn "))
                .map(|rest| rest.split('(').next().unwrap_or_default().to_owned())
                .collect::<Vec<_>>()
        })
        .collect();
    names.sort();
    assert_eq!(names, DECLARED);
}

#[test]
fn a_use_after_release_of_a_stream_or_descriptor_is_a_candidate() {
    if !clang_available() {
        return;
    }
    let source = "\
void stream_after_close(void *b) {
    FILE *f = fopen(\"x\", \"r\");
    if (!f) return;
    fclose(f);
    fread(b, 1, 4, f);
}
void descriptor_after_close(void) {
    int fd = open(\"x\", O_RDONLY);
    if (fd < 0) return;
    close(fd);
    lseek(fd, 0, SEEK_SET);
}
void descriptor_use_then_close(void) {
    int fd = open(\"x\", O_RDWR);
    if (fd < 0) return;
    ftruncate(fd, 0);
    posix_fallocate(fd, 0, 16);
    shutdown(fd, SHUT_RDWR);
    close(fd);
}
";
    let rows = rows_locked(source);
    let stream = &rows["stream_after_close"];
    assert_eq!(stream.status, AnalysisStatus::Unsafe, "{stream:?}");
    assert!(stream.has("UseAfterClose"), "{stream:?}");
    let descriptor = &rows["descriptor_after_close"];
    assert_eq!(descriptor.status, AnalysisStatus::Unsafe, "{descriptor:?}");
    assert!(descriptor.has("UseAfterClose"), "{descriptor:?}");
    let used = &rows["descriptor_use_then_close"];
    assert!(used.safe(), "{used:?}");
}

#[test]
fn a_thread_specific_value_is_retained_and_its_read_back_owns_nothing() {
    if !clang_available() {
        return;
    }
    let source = "\
void set_heap(void) { void *p = malloc(4); if (!p) return; pthread_setspecific(key, p); }
void set_formal(void *p) { pthread_setspecific(key, p); }
void set_then_free(void) { void *p = malloc(4); if (!p) return; pthread_setspecific(key, p); free(p); }
void get_free(void) { void *p = pthread_getspecific(key); free(p); }
void get_free_twice(void) { void *p = pthread_getspecific(key); free(p); free(p); }
";
    let rows = rows_locked(source);
    // Card FQ-41: a value only held (`set_formal`) is `Pending` for a review;
    // a heap value the review would leave leaking or released while held
    // stays `Unknown`.
    for name in ["set_heap", "set_formal", "set_then_free"] {
        let row = &rows[name];
        assert_ne!(row.status, AnalysisStatus::Safe, "{name}: {row:?}");
        if row.status != AnalysisStatus::Unknown {
            assert_eq!(row.status, held_status(row), "{name}: {row:?}");
        }
        assert!(row.has("retention-undecided"), "{name}: {row:?}");
    }
    // The result carries no identity: a release of it is refused, never
    // credited and never accused.
    for name in ["get_free", "get_free_twice"] {
        let row = &rows[name];
        assert_eq!(row.status, AnalysisStatus::Unknown, "{name}: {row:?}");
        assert!(!row.has("call to uncontracted"), "{name}: {row:?}");
    }
}

#[test]
fn a_release_of_a_record_buffer_or_an_alias_is_never_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
int buffer_freed_while_held(const char *u) {
    struct passwd pw; struct passwd *res = NULL; char *buf = malloc(64); int ok;
    if (!buf) return -1;
    ok = getpwnam_r(u, &pw, buf, 64, &res);
    free(buf);
    return ok;
}
int local_buffer(const char *u) {
    struct passwd pw; struct passwd *res = NULL; char buf[256];
    return getpwnam_r(u, &pw, buf, sizeof buf, &res);
}
int group_buffer_freed_while_held(const char *g) {
    struct group gr; struct group *res = NULL; char *buf = malloc(64); int ok;
    if (!buf) return -1;
    ok = getgrnam_r(g, &gr, buf, 64, &res);
    free(buf);
    return ok;
}
void alias_released(void) {
    char *d = malloc(8);
    if (!d) return;
    d[0] = 0;
    char *r = strcat(d, \"a\");
    free(r);
}
void base_released(void) {
    char *d = malloc(8);
    if (!d) return;
    d[0] = 0;
    strcat(d, \"a\");
    free(d);
}
";
    let rows = rows_locked(source);
    for name in ["buffer_freed_while_held", "group_buffer_freed_while_held"] {
        let row = &rows[name];
        assert_eq!(row.status, AnalysisStatus::Unknown, "{name}: {row:?}");
        assert!(row.has("retention-released-while-held"), "{name}: {row:?}");
    }
    let local = &rows["local_buffer"];
    assert_eq!(local.status, held_status(local), "{local:?}");
    assert!(local.has("retention-undecided"), "{local:?}");
    let alias = &rows["alias_released"];
    assert_ne!(alias.status, AnalysisStatus::Safe, "{alias:?}");
    let base = &rows["base_released"];
    assert!(base.safe(), "{base:?}");
}

// Card W43-LIBC-ABI-READER-SHAPES: the address-taking socket calls, read
// through glibc's `_GNU_SOURCE` transparent unions (gateway rule 12u,
// amended), and `strtoll`/`strtoull` through their leading `__extension__`.

/// The section marker of card W43-LIBC-ABI-READER-SHAPES in `socket.qv`.
const READER_SHAPES_SECTION: &str = "// ## Card W43-LIBC-ABI-READER-SHAPES";

/// The generated inventory lock for `quirin-provider-libc`, read as a
/// compile-time include so every name in `READER_SHAPES_SECTION` is related
/// to its locked declaration entry.
const LIBC_INVENTORY_LOCK: &str =
    include_str!("../../../providers/quirin-provider-libc/contract-inventory.lock");

/// Parse all `extern fn <name>` declarations under `READER_SHAPES_SECTION` in
/// `socket_text`, returning them sorted and deduplicated.
fn reader_shapes_section_names(socket_text: &str) -> Result<Vec<String>, String> {
    let at = socket_text
        .find(READER_SHAPES_SECTION)
        .ok_or_else(|| format!("missing section marker `{READER_SHAPES_SECTION}` in socket.qv"))?;
    // The section runs to the next `// ## ` section marker: the address
    // lookup section (`getaddrinfo`, `freeaddrinfo`) follows it and is not
    // this card's.
    let rest = &socket_text[at..];
    let section = rest[READER_SHAPES_SECTION.len()..]
        .find("\n// ## ")
        .map_or(rest, |end| &rest[..READER_SHAPES_SECTION.len() + end]);
    let mut names: Vec<String> = section
        .lines()
        .filter_map(|line| line.strip_prefix("extern fn "))
        .map(|rest| rest.split('(').next().unwrap_or_default().trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect();
    if names.is_empty() {
        return Err(format!(
            "section `{READER_SHAPES_SECTION}` in socket.qv declares no `extern fn` names"
        ));
    }
    names.sort();
    names.dedup();
    Ok(names)
}

/// Extract all locked declaration names for `libc/socket.qv` from
/// `quirin-provider-libc/contract-inventory.lock`.
fn socket_inventory_lock_names(lock_json: &str) -> Result<BTreeSet<String>, String> {
    let doc: serde_json::Value = serde_json::from_str(lock_json)
        .map_err(|e| format!("invalid contract-inventory.lock JSON: {e}"))?;
    let decls = doc["files"]["libc/socket.qv"]["declarations"]
        .as_array()
        .ok_or_else(|| {
            "contract-inventory.lock missing files[\"libc/socket.qv\"][\"declarations\"]".to_owned()
        })?;
    let mut names = BTreeSet::new();
    for decl in decls {
        let name = decl["name"].as_str().ok_or_else(|| {
            "declaration entry in contract-inventory.lock missing `name`".to_owned()
        })?;
        names.insert(name.to_owned());
    }
    Ok(names)
}

/// Verify the structural relations for `READER_SHAPES_SECTION`:
/// (a) every parsed `extern fn` name exists in `contract-inventory.lock`, and
/// (b) every parsed name has a corresponding `c_<name>` caller in `callers_source`.
fn check_reader_shapes_relations(
    socket_text: &str,
    lock_json: &str,
    callers_source: &str,
) -> Result<Vec<String>, String> {
    let names = reader_shapes_section_names(socket_text)?;
    let locked = socket_inventory_lock_names(lock_json)?;
    let missing_in_lock: Vec<&str> = names
        .iter()
        .filter(|name| !locked.contains(name.as_str()))
        .map(String::as_str)
        .collect();
    if !missing_in_lock.is_empty() {
        return Err(format!(
            "READER_SHAPES_SECTION declarations absent from contract-inventory.lock: {missing_in_lock:?}"
        ));
    }
    let missing_callers: Vec<String> = names
        .iter()
        .filter(|name| !callers_source.contains(&format!("{}(", caller_of(name))))
        .map(|name| caller_of(name))
        .collect();
    if !missing_callers.is_empty() {
        return Err(format!(
            "READER_SHAPES_SECTION declarations missing pass-through callers in READER_SHAPES_CALLERS: {missing_callers:?}"
        ));
    }
    Ok(names)
}

fn socket_module_text() -> &'static str {
    MODULES
        .iter()
        .find(|(name, _)| *name == "libc/socket.qv")
        .map(|(_, text)| *text)
        .expect("socket module")
}

/// One caller per newly readable or newly declared call. `getpeername` was
/// declared before the card and withdrawn in every `_GNU_SOURCE` unit;
/// `strtoll` and `strtoull` were declared and withdrawn in every unit.
const READER_SHAPES_CALLERS: &str = "\
int c_bind(int fd, const struct sockaddr *a, socklen_t l) { return bind(fd, a, l); }
int c_connect(int fd, const struct sockaddr *a, socklen_t l) { return connect(fd, a, l); }
ssize_t c_sendto(int fd, const void *b, size_t n, const struct sockaddr *a, socklen_t l) {
    return sendto(fd, b, n, 0, a, l);
}
ssize_t c_recvfrom(int fd, void *b, size_t n, struct sockaddr *a, socklen_t *l) {
    return recvfrom(fd, b, n, 0, a, l);
}
int c_getsockname(int fd, struct sockaddr *a, socklen_t *l) { return getsockname(fd, a, l); }
int c_inet_pton(int af, const char *s, void *d) { return inet_pton(af, s, d); }
const char *c_inet_ntop(int af, const void *s, char *d, socklen_t n) {
    return inet_ntop(af, s, d, n);
}
int c_getpeername(int fd, struct sockaddr *a, socklen_t *l) { return getpeername(fd, a, l); }
void c_accept(int fd) { int c = accept(fd, NULL, NULL); if (c < 0) return; close(c); }
void c_accept4(int fd) {
    int c = accept4(fd, NULL, NULL, SOCK_CLOEXEC);
    if (c < 0) return;
    close(c);
}
long long c_strtoll(const char *s) { return strtoll(s, NULL, 10); }
unsigned long long c_strtoull(const char *s) { return strtoull(s, NULL, 10); }
";

#[test]
fn the_reader_shapes_section_agrees_with_inventory_lock_and_callers() {
    let names = check_reader_shapes_relations(
        socket_module_text(),
        LIBC_INVENTORY_LOCK,
        READER_SHAPES_CALLERS,
    )
    .expect("READER_SHAPES_SECTION must match contract-inventory.lock and READER_SHAPES_CALLERS");
    assert!(!names.is_empty());
}

#[test]
fn reader_shapes_relation_refuses_missing_caller_or_unlocked_declaration() {
    let base_socket = socket_module_text();
    // The extra declaration goes at the end of this card's section, before
    // the section that follows it.
    let at = base_socket
        .find(READER_SHAPES_SECTION)
        .expect("section marker");
    let end = base_socket[at + READER_SHAPES_SECTION.len()..]
        .find("\n// ## ")
        .map_or(base_socket.len(), |end| {
            at + READER_SHAPES_SECTION.len() + end
        });
    let with_extra = format!(
        "{}\nextern fn fake_sock_op(fd: i32) -> i32\ncontract {{\n    requires resource_contract_v1;\n}};\n{}",
        &base_socket[..end],
        &base_socket[end..]
    );
    // Drift 1: declaration present in socket.qv but absent from contract-inventory.lock.
    let err =
        check_reader_shapes_relations(&with_extra, LIBC_INVENTORY_LOCK, READER_SHAPES_CALLERS)
            .expect_err("unlocked declaration must fail closed");
    assert!(
        err.contains("fake_sock_op") && err.contains("contract-inventory.lock"),
        "unexpected error: {err}"
    );
    // Drift 2: declaration present in socket.qv and in contract-inventory.lock,
    // but missing its `c_fake_sock_op` caller in READER_SHAPES_CALLERS.
    let mut lock_doc: serde_json::Value = serde_json::from_str(LIBC_INVENTORY_LOCK).unwrap();
    lock_doc["files"]["libc/socket.qv"]["declarations"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({ "name": "fake_sock_op", "clauses": 1 }));
    let updated_lock = serde_json::to_string(&lock_doc).unwrap();
    let err = check_reader_shapes_relations(&with_extra, &updated_lock, READER_SHAPES_CALLERS)
        .expect_err("missing caller must fail closed");
    assert!(
        err.contains("c_fake_sock_op"),
        "expected missing caller name in error, got: {err}"
    );
    // Drift 3: missing section marker.
    let err = check_reader_shapes_relations(
        "module contract;\n",
        LIBC_INVENTORY_LOCK,
        READER_SHAPES_CALLERS,
    )
    .expect_err("missing section marker must fail closed");
    assert!(
        err.contains(READER_SHAPES_SECTION),
        "unexpected error: {err}"
    );
}

#[test]
fn every_address_taking_call_agrees_under_gnu_source_and_admits_its_caller() {
    if !clang_available() {
        return;
    }
    let section_names = check_reader_shapes_relations(
        socket_module_text(),
        LIBC_INVENTORY_LOCK,
        READER_SHAPES_CALLERS,
    )
    .expect("reader-shapes section relation must hold");
    let rows = rows_locked(READER_SHAPES_CALLERS);
    for name in
        section_names
            .iter()
            .map(String::as_str)
            .chain(["getpeername", "strtoll", "strtoull"])
    {
        let row = &rows[&caller_of(name)];
        assert!(row.safe(), "{name}: {row:?}");
    }
}

#[test]
fn without_the_section_the_new_calls_stay_uncontracted() {
    if !clang_available() {
        return;
    }
    let section_names = reader_shapes_section_names(socket_module_text())
        .expect("reader-shapes section names must parse");
    // `contracts(false)` cuts `socket.qv` at the earlier card's section,
    // which this card's follows.
    let rows = rows(READER_SHAPES_CALLERS, &contracts(false));
    for name in &section_names {
        let row = &rows[&caller_of(name)];
        assert_eq!(row.status, AnalysisStatus::Unknown, "{name}: {row:?}");
        assert!(
            row.has(&format!("call to uncontracted function `{name}`")),
            "{name}: {row:?}"
        );
    }
}

#[test]
fn an_accepted_descriptor_is_owned_by_its_caller() {
    if !clang_available() {
        return;
    }
    let source = "\
void accept_leaked(int fd) { int c = accept(fd, NULL, NULL); if (c < 0) return; }
void accept4_leaked(int fd) { int c = accept4(fd, NULL, NULL, 0); if (c < 0) return; }
void accept_used_after_close(int fd, const void *b) {
    int c = accept(fd, NULL, NULL);
    if (c < 0) return;
    close(c);
    send(c, b, 1, 0);
}
";
    let rows = rows_locked(source);
    for name in ["accept_leaked", "accept4_leaked"] {
        let row = &rows[name];
        assert_ne!(row.status, AnalysisStatus::Safe, "{name}: {row:?}");
        assert!(!row.has("call to uncontracted"), "{name}: {row:?}");
    }
    let used = &rows["accept_used_after_close"];
    assert_eq!(used.status, AnalysisStatus::Unsafe, "{used:?}");
    assert!(used.has("UseAfterClose"), "{used:?}");
}

/// Card FQ-41: every case under the production modules, replayed through
/// `rows_locked` and pinned by `locks/libc_gap_declarations.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(MODULES);
    let session = verdict_lock::replay_suite(
        "libc_gap_declarations",
        "unit",
        "libc",
        &contracts_sha,
        &[
            (
                "every_declaration_agrees_with_glibc_and_admits_its_pass_through_caller",
                every_declaration_agrees_with_glibc_and_admits_its_pass_through_caller as fn(),
            ),
            (
                "a_use_after_release_of_a_stream_or_descriptor_is_a_candidate",
                a_use_after_release_of_a_stream_or_descriptor_is_a_candidate as fn(),
            ),
            (
                "a_thread_specific_value_is_retained_and_its_read_back_owns_nothing",
                a_thread_specific_value_is_retained_and_its_read_back_owns_nothing as fn(),
            ),
            (
                "a_release_of_a_record_buffer_or_an_alias_is_never_safe",
                a_release_of_a_record_buffer_or_an_alias_is_never_safe as fn(),
            ),
            (
                "every_address_taking_call_agrees_under_gnu_source_and_admits_its_caller",
                every_address_taking_call_agrees_under_gnu_source_and_admits_its_caller as fn(),
            ),
            (
                "an_accepted_descriptor_is_owned_by_its_caller",
                an_accepted_descriptor_is_owned_by_its_caller as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/libc_gap_declarations.verdicts.lock"));
}
