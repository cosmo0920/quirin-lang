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

//! Card STD-MODULES-LIBC-CONTRACTS: the libc calls the standard modules'
//! emitted C makes that `quirin-provider-libc` now declares
//! (`docs/reports/std-modules-libc-contracts/`), one test per group:
//!
//! * **stdio** (`fwrite`): a write to an open stream is `Safe`, a write
//!   after `fclose` is a `UseAfterClose` candidate;
//! * **socket** (`htons`): a socket whose port goes through `htons` and is
//!   closed is `Safe`, one left open is a leak candidate;
//! * **threads** (`pthread_equal`, `sched_yield`, `thrd_equal`,
//!   `thrd_yield`): a call between an allocation and its release is `Safe`,
//!   and the same call with the release missing is a leak candidate.
//!
//! In each group the same calls without the card's declarations keep the
//! `call to uncontracted function` refusal, and the functions still left
//! undeclared (`socketpair`, `atexit`, `pthread_create`, `thrd_create`,
//! `pthread_mutex_init`, `pthread_mutex_destroy`) still refuse. `thrd_join`
//! (card STD-MODULES-C11-THRD-JOIN) is declared with
//! `requires resource_thread_sync(thr, join)` and therefore loads cleanly and
//! refuses fail-closed on the per-unit resource route (not as uncontracted).
//! The production modules are loaded byte for byte and the units include
//! the audited host's glibc headers, so each declaration is compared with the
//! prototype the units see; this binary is GNU/Linux only.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::{Row, clang_available, summary_of};

const MODULES: &[(&str, &str)] = &[
    (
        "libc/memory.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/memory.qv"),
    ),
    (
        "libc/socket.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/socket.qv"),
    ),
    (
        "libc/stdio.qv",
        include_str!("../../../../providers/quirin-provider-libc/contracts/libc/stdio.qv"),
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
];

/// The six names this card declares.
const DECLARED: [&str; 6] = [
    "fwrite",
    "htons",
    "pthread_equal",
    "sched_yield",
    "thrd_equal",
    "thrd_yield",
];

/// `text` with the `extern fn NAME(...) contract { ... };` block of every
/// name in `DECLARED` removed: the modules this card added to.
fn without_card(text: &str) -> String {
    let mut out = String::new();
    let mut skipping = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("extern fn ") {
            let name = rest.split('(').next().unwrap_or_default();
            skipping = DECLARED.contains(&name);
        }
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
        if skipping && line == "};" {
            skipping = false;
        }
    }
    out
}

fn contracts(with_card: bool) -> ResourceContracts {
    let files: BTreeMap<String, String> = MODULES
        .iter()
        .map(|(name, text)| {
            let text = text.replace("\r\n", "\n");
            let text = if with_card { text } else { without_card(&text) };
            ((*name).to_owned(), text)
        })
        .collect();
    load_resource_contract_sources(&files).expect("the libc modules load")
}

/// The glibc headers the emitted standard-module programs include on
/// GNU/Linux. The binary is `cfg(all(target_os = "linux", target_env =
/// "gnu"))`, so these headers are never read on Windows: llp64-scan: allow
const HEADERS: &str = "\
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <netinet/in.h>
#include <pthread.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <threads.h>
#include <unistd.h>
";

/// Every row of the unit `HEADERS + source`, keyed by function; `entry` is
/// any function the unit defines.
fn rows(source: &str, entry: &str, environment: &ResourceContracts) -> BTreeMap<String, Row> {
    let text = format!("{HEADERS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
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

/// Checks one group: every `safe` function is `Safe` with the card and
/// refuses without it, naming `callee`; every `misuse` function is `Unsafe`
/// with a diagnostic containing `candidate`.
fn check_group(source: &str, safe: &[(&str, &str)], misuse: &[(&str, &str)], candidate: &str) {
    let entry = safe[0].0;
    let with = rows(source, entry, &contracts(true));
    let without = rows(source, entry, &contracts(false));
    for (name, callee) in safe {
        let row = &with[*name];
        assert!(row.safe(), "{name} with the card: {row:?}");
        let row = &without[*name];
        assert_eq!(
            row.status,
            AnalysisStatus::Unknown,
            "{name} without: {row:?}"
        );
        assert!(
            row.has(&format!("call to uncontracted function `{callee}`")),
            "{name} without: {row:?}"
        );
    }
    for (name, callee) in misuse {
        let row = &with[*name];
        assert_eq!(
            row.status,
            AnalysisStatus::Unsafe,
            "{name} with the card: {row:?}"
        );
        assert!(row.has(candidate), "{name} with the card: {row:?}");
        assert!(!row.has("call to uncontracted"), "{name}: {row:?}");
        let row = &without[*name];
        assert_ne!(row.status, AnalysisStatus::Safe, "{name} without: {row:?}");
        assert!(
            row.has(&format!("call to uncontracted function `{callee}`")),
            "{name} without: {row:?}"
        );
    }
}

#[test]
fn stdio_fwrite_uses_an_open_stream_and_a_write_after_fclose_is_a_candidate() {
    if !clang_available() {
        return;
    }
    let source = "\
size_t write_pass(const void *b, FILE *f) { return fwrite(b, 1, 4, f); }
int write_open(const char *line) {
    FILE *f = fopen(\"x\", \"w\");
    if (!f) return -1;
    size_t n = fwrite(line, 1, 4, f);
    fclose(f);
    return n == 4 ? 0 : -1;
}
void write_after_close(const char *line) {
    FILE *f = fopen(\"x\", \"w\");
    if (!f) return;
    fclose(f);
    fwrite(line, 1, 4, f);
}
";
    check_group(
        source,
        &[("write_pass", "fwrite"), ("write_open", "fwrite")],
        &[("write_after_close", "fwrite")],
        "UseAfterClose",
    );
}

#[test]
fn socket_htons_is_a_scalar_and_a_socket_left_open_is_a_leak_candidate() {
    if !clang_available() {
        return;
    }
    let source = "\
unsigned short port_pass(unsigned short p) { return htons(p); }
int port_closed(unsigned short p) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    unsigned short n = htons(p);
    close(fd);
    return n;
}
int port_leaked(unsigned short p) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
    return htons(p);
}
";
    check_group(
        source,
        &[("port_pass", "htons"), ("port_closed", "htons")],
        &[("port_leaked", "htons")],
        "Leak",
    );
}

#[test]
fn threads_identity_and_yield_calls_are_scalars_and_a_missing_release_is_a_leak_candidate() {
    if !clang_available() {
        return;
    }
    let source = "\
int same_posix(pthread_t a, pthread_t b) { return pthread_equal(a, b); }
int yield_posix(void) { return sched_yield(); }
int same_c11(thrd_t a, thrd_t b) { return thrd_equal(a, b); }
void yield_c11(void) { thrd_yield(); }
int same_self(pthread_t a) { return pthread_equal(pthread_self(), a); }
int held_across(thrd_t a, thrd_t b) {
    void *p = malloc(8);
    if (!p) return -1;
    thrd_yield();
    int same = thrd_equal(a, b);
    free(p);
    return same;
}
int leaked_across(void) {
    void *p = malloc(8);
    if (!p) return -1;
    return sched_yield();
}
";
    check_group(
        source,
        &[
            ("same_posix", "pthread_equal"),
            ("yield_posix", "sched_yield"),
            ("same_c11", "thrd_equal"),
            ("yield_c11", "thrd_yield"),
            ("same_self", "pthread_equal"),
            ("held_across", "thrd_yield"),
        ],
        &[("leaked_across", "sched_yield")],
        "Leak",
    );
}

#[test]
fn the_functions_the_card_leaves_undeclared_still_refuse() {
    if !clang_available() {
        return;
    }
    let source = "\
static void at_end(void) {}
static void *start_posix(void *arg) { return arg; }
static int start_c11(void *arg) { (void)arg; return 0; }
int pair(int *fds) { return socketpair(AF_UNIX, SOCK_STREAM, 0, fds); }
int registered(void) { return atexit(at_end); }
int spawned_posix(pthread_t *t) { return pthread_create(t, NULL, start_posix, NULL); }
int spawned_c11(thrd_t *t) { return thrd_create(t, start_c11, NULL); }
int mutex_lifecycle(pthread_mutex_t *m) {
    if (pthread_mutex_init(m, NULL) != 0) return -1;
    return pthread_mutex_destroy(m);
}
";
    let rows = rows(source, "pair", &contracts(true));
    for (name, callee) in [
        ("pair", "socketpair"),
        ("registered", "atexit"),
        ("spawned_posix", "pthread_create"),
        ("spawned_c11", "thrd_create"),
        ("mutex_lifecycle", "pthread_mutex_init"),
    ] {
        let row = &rows[name];
        assert_eq!(row.status, AnalysisStatus::Unknown, "{name}: {row:?}");
        assert!(
            row.has(&format!("call to uncontracted function `{callee}`")),
            "{name}: {row:?}"
        );
    }
}

#[test]
fn thrd_join_loads_and_refuses_fail_closed_on_per_unit_resource_route() {
    let env = contracts(true);
    assert!(
        env.contract("thrd_join").is_some(),
        "thrd_join must load from libc/threads.qv"
    );
    let obligations = qcore_contract::contract_loader::declared_thread_sync_obligations(&env)
        .expect("thread sync obligations rederive cleanly");
    let thrd_join = obligations
        .get("thrd_join")
        .expect("thrd_join carries resource_thread_sync(thr, join)");
    assert_eq!(
        thrd_join.operation,
        qcore_contract::contract_loader::ThreadSyncOperation::Join
    );
    assert_eq!(thrd_join.parameter, 0);
    assert_eq!(thrd_join.mutex, None);

    if !clang_available() {
        return;
    }
    let source = "\
int joined_with_res(thrd_t t) { int r = 0; return thrd_join(t, &r); }
int joined_null_res(thrd_t t) { return thrd_join(t, NULL); }
";
    let got = rows(source, "joined_with_res", &env);
    for name in ["joined_with_res", "joined_null_res"] {
        let row = &got[name];
        assert_eq!(
            row.status,
            AnalysisStatus::Unknown,
            "{name} must stay Unknown without 10q census discharge: {row:?}"
        );
        assert!(
            !row.has("call to uncontracted function `thrd_join`"),
            "{name} must be refused by its thread-sync obligation, not as uncontracted: {row:?}"
        );
        assert!(
            row.has("resource_thread_sync") || row.has("thread-synchronization"),
            "{name} must name the thread-sync obligation refusal: {row:?}"
        );
    }
}

#[test]
fn the_cards_declarations_are_exactly_the_declared_names() {
    let names: Vec<String> = MODULES
        .iter()
        .flat_map(|(_, text)| {
            text.lines()
                .filter_map(|line| line.strip_prefix("extern fn "))
                .map(|rest| rest.split('(').next().unwrap_or_default().to_owned())
                .collect::<Vec<_>>()
        })
        .filter(|name| DECLARED.contains(&name.as_str()))
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(sorted, DECLARED, "each name declared exactly once");
    let card = contracts(true);
    let base = contracts(false);
    for name in DECLARED {
        assert!(card.contract(name).is_some(), "{name} loads with the card");
        assert!(
            base.contract(name).is_none(),
            "{name} absent without the card"
        );
    }
}
