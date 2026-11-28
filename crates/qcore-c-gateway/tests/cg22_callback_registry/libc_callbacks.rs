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

//! Card LIBC-CALLBACK-DECLARATIONS (gateway rule 10j amended; rule 13u's
//! reading at the libc callees): the production declarations of `bsearch`,
//! `qsort` (`libc/stdlib.qv`), `pthread_once` and `call_once`
//! (`libc/threads.qv`), each with one `resource_callback_invoked` clause, over
//! the callback-actual classes the brief names:
//!
//! * a directly named function whose W4 summary is the identity: the premise
//!   is discharged and the call reads as its custody contract (`Safe`);
//! * a named function that releases, keeps or reaches through its argument:
//!   `callback-effectful`;
//! * an indirect function pointer (a formal, a member read): `callback-undecided`;
//! * an external function with no contract in force: `callback-uncontracted`;
//! * `sigaction`, whose handler the kernel keeps: undeclared, so its call is
//!   `call to uncontracted function`.
//!
//! `bsearch`'s result is `resource_return_interior(base, nullable)`: it is
//! NULL-checked as a nullable result, and a use after `base`'s release is
//! never `Safe`.
//!
//! Every libc prototype is spelled in the fixture text (size types as
//! `__SIZE_TYPE__`, the LLP64 notice, `docs/development/windows-types.md`).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::{Row, clang_available, summary_of};

fn production() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "libc/stdlib.qv".to_owned(),
            include_str!("../../../../providers/quirin-provider-libc/contracts/libc/stdlib.qv")
                .to_owned(),
        ),
        (
            "libc/threads.qv".to_owned(),
            include_str!("../../../../providers/quirin-provider-libc/contracts/libc/threads.qv")
                .to_owned(),
        ),
        (
            "libc/memory.qv".to_owned(),
            include_str!("../../../../providers/quirin-provider-libc/contracts/libc/memory.qv")
                .to_owned(),
        ),
    ]))
    .expect("the libc contracts load")
}

/// The libc prototypes, as the analysed units declare them; `once_flag` is
/// glibc's `__once_flag` (a struct holding one `int`), `pthread_once_t` an
/// `int`. `size_t` spelled `__SIZE_TYPE__` (LLP64 notice).
const PRELUDE: &str = "\
#include <stddef.h>
void *malloc(__SIZE_TYPE__ size);
void free(void *ptr);
void *bsearch(const void *key, const void *base, __SIZE_TYPE__ nmemb, __SIZE_TYPE__ size, int (*compar)(const void *, const void *));
void qsort(void *base, __SIZE_TYPE__ nmemb, __SIZE_TYPE__ size, int (*compar)(const void *, const void *));
typedef int pthread_once_t;
int pthread_once(pthread_once_t *once_control, void (*init_routine)(void));
typedef struct { int __data; } once_flag;
void call_once(once_flag *flag, void (*func)(void));
struct sigaction { void (*sa_handler)(int); unsigned long sa_flags; };
int sigaction(int sig, const struct sigaction *act, struct sigaction *oldact);
int ext_cmp(const void *a, const void *b);
void ext_init(void);
struct holder { int (*cmp)(const void *, const void *); void (*init)(void); };
";

const FIXTURE: &str = "\
static int cmp_identity(const void *a, const void *b) { return *(const int *)a - *(const int *)b; }
static int cmp_releases(const void *a, const void *b) { free((void *)a); return 0; }
static const void *kept;
static int cmp_keeps(const void *a, const void *b) { kept = a; return 0; }
static int counter;
static int cmp_counts(const void *a, const void *b) { counter++; return 0; }
static int *table;
static void init_identity(void) { counter = 1; }
static void init_allocates(void) { table = malloc(16); }
static void init_releases(void) { free(table); table = 0; }
static pthread_once_t once_control;
static once_flag once;
static void on_signal(int sig) { counter = sig; }

void sort_identity(int *v) { qsort(v, 4, sizeof(int), cmp_identity); }
void sort_releases(int *v) { qsort(v, 4, sizeof(int), cmp_releases); }
void sort_keeps(int *v) { qsort(v, 4, sizeof(int), cmp_keeps); }
void sort_counts(int *v) { qsort(v, 4, sizeof(int), cmp_counts); }
void sort_formal(int *v, int (*f)(const void *, const void *)) { qsort(v, 4, sizeof(int), f); }
void sort_member(int *v, struct holder *h) { qsort(v, 4, sizeof(int), h->cmp); }
void sort_external(int *v) { qsort(v, 4, sizeof(int), ext_cmp); }

int find_identity(int *v, int k) { int *p = bsearch(&k, v, 4, sizeof(int), cmp_identity); return p ? *p : -1; }
int find_releases(int *v, int k) { int *p = bsearch(&k, v, 4, sizeof(int), cmp_releases); return p ? *p : -1; }
int find_keeps(int *v, int k) { int *p = bsearch(&k, v, 4, sizeof(int), cmp_keeps); return p ? *p : -1; }
int find_formal(int *v, int k, int (*f)(const void *, const void *)) { int *p = bsearch(&k, v, 4, sizeof(int), f); return p ? *p : -1; }
int find_external(int *v, int k) { int *p = bsearch(&k, v, 4, sizeof(int), ext_cmp); return p ? *p : -1; }
int find_unchecked(int *v, int k) { int *p = bsearch(&k, v, 4, sizeof(int), cmp_identity); return *p; }
int find_owned(int k) {
    int *v = malloc(4 * sizeof(int));
    int *p;
    int r;
    if (!v) return -1;
    v[0] = 1; v[1] = 2; v[2] = 3; v[3] = 4;
    p = bsearch(&k, v, 4, sizeof(int), cmp_identity);
    r = p ? *p : -1;
    free(v);
    return r;
}
int find_after_release(int k) {
    int *v = malloc(4 * sizeof(int));
    int *p;
    if (!v) return -1;
    v[0] = 1; v[1] = 2; v[2] = 3; v[3] = 4;
    p = bsearch(&k, v, 4, sizeof(int), cmp_identity);
    free(v);
    return p ? *p : -1;
}

int once_identity(void) { return pthread_once(&once_control, init_identity); }
int once_allocates(void) { return pthread_once(&once_control, init_allocates); }
int once_releases(void) { return pthread_once(&once_control, init_releases); }
int once_member(struct holder *h) { return pthread_once(&once_control, h->init); }
int once_formal(void (*f)(void)) { return pthread_once(&once_control, f); }
int once_external(void) { return pthread_once(&once_control, ext_init); }

void c11_once_identity(void) { call_once(&once, init_identity); }
void c11_once_allocates(void) { call_once(&once, init_allocates); }
void c11_once_releases(void) { call_once(&once, init_releases); }
void c11_once_formal(void (*f)(void)) { call_once(&once, f); }
void c11_once_external(void) { call_once(&once, ext_init); }

int install_handler(void) { struct sigaction sa; sa.sa_handler = on_signal; sa.sa_flags = 0; return sigaction(2, &sa, NULL); }
";

fn rows(entry: &str) -> BTreeMap<String, Row> {
    let text = format!("{PRELUDE}\n{FIXTURE}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        entry,
        &production(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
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
                    unsupported: row
                        .diagnostics
                        .iter()
                        .filter_map(|d| match &d.kind {
                            LegacyDiagnosticKind::Unsupported { description } => {
                                Some(description.clone())
                            }
                            _ => None,
                        })
                        .collect(),
                    kinds: row
                        .diagnostics
                        .iter()
                        .map(|d| format!("{:?}", d.kind))
                        .collect(),
                },
            )
        })
        .collect()
}

/// `SITE_VECTORS` of `QCore.LibcCallbackPremise.siteVectors`: (fixture
/// function, callee, actual class, outcome kind: 0 discharged (`Safe`), 1
/// undeclared, 2 `callback-undecided`, 3 `callback-uncontracted`, 4
/// `callback-effectful`). The actual words are the Lean constructors'.
const SITE_VECTORS: &[(&str, &str, &str, u8)] = &[
    ("sort_identity", "qsort", "provedIdentity", 0),
    ("sort_releases", "qsort", "effectful", 4),
    ("sort_formal", "qsort", "indirect", 2),
    ("sort_external", "qsort", "uncontracted", 3),
    ("find_identity", "bsearch", "provedIdentity", 0),
    ("find_releases", "bsearch", "effectful", 4),
    ("find_formal", "bsearch", "indirect", 2),
    ("find_external", "bsearch", "uncontracted", 3),
    ("once_identity", "pthread_once", "provedIdentity", 0),
    ("once_formal", "pthread_once", "indirect", 2),
    ("once_external", "pthread_once", "uncontracted", 3),
    ("c11_once_identity", "call_once", "provedIdentity", 0),
    ("c11_once_formal", "call_once", "indirect", 2),
    ("c11_once_external", "call_once", "uncontracted", 3),
    ("install_handler", "sigaction", "provedIdentity", 1),
];

/// `INTERIOR_VECTORS` of `QCore.LibcCallbackPremise.interiorVectors`:
/// (fixture function, NULL-checked?, `base` live at the use?, `Safe`?).
const INTERIOR_VECTORS: &[(&str, bool, bool, bool)] = &[
    ("find_owned", true, true, true),
    ("find_unchecked", false, true, false),
    ("find_after_release", true, false, false),
];

fn outcome_holds(row: &Row, callee: &str, kind: u8) -> bool {
    let at_callee = row.refused_with(&format!("call to `{callee}`"));
    match kind {
        0 => row.safe(),
        1 => row.refused_with(&format!("call to uncontracted function `{callee}`")),
        2 => at_callee && row.refused_with("callback-undecided"),
        3 => at_callee && row.refused_with("callback-uncontracted"),
        4 => at_callee && row.refused_with("callback-effectful"),
        _ => false,
    }
}

#[test]
fn the_callback_premise_is_discharged_only_by_a_proved_actual() {
    if !clang_available() {
        return;
    }
    let rows = rows("install_handler");
    // The proved actuals are themselves `Safe` rows: their W4 summary is the
    // identity the premise asks for.
    for name in ["cmp_identity", "init_identity"] {
        assert!(rows[name].safe(), "{name}: {:?}", rows[name]);
    }
    for (function, callee, actual, kind) in SITE_VECTORS {
        let row = &rows[*function];
        assert!(
            outcome_holds(row, callee, *kind),
            "{function} ({callee}, {actual}) expected kind {kind}: {row:?}"
        );
    }
}

#[test]
fn a_keeping_or_global_reaching_callback_never_discharges_the_premise() {
    if !clang_available() {
        return;
    }
    let rows = rows("install_handler");
    // A comparator that keeps its argument in a static, or bumps a counter
    // (an operation outside the projection), has no contract in force; an
    // initialiser that publishes an allocation into, or releases, a static
    // has none either. Each refuses the call; none reads as benign.
    for (function, callee) in [
        ("sort_keeps", "qsort"),
        ("sort_counts", "qsort"),
        ("find_keeps", "bsearch"),
        ("once_allocates", "pthread_once"),
        ("once_releases", "pthread_once"),
        ("c11_once_allocates", "call_once"),
        ("c11_once_releases", "call_once"),
    ] {
        assert!(
            outcome_holds(&rows[function], callee, 3),
            "{function}: {:?}",
            rows[function]
        );
    }
    // A member read as the actual is refused before the call.
    for function in ["sort_member", "once_member"] {
        assert!(
            rows[function].status != AnalysisStatus::Safe,
            "{function}: {:?}",
            rows[function]
        );
    }
}

#[test]
fn bsearch_returns_an_interior_nullable_pointer_into_base() {
    if !clang_available() {
        return;
    }
    let rows = rows("install_handler");
    for (function, checked, live, safe) in INTERIOR_VECTORS {
        let row = &rows[*function];
        assert_eq!(
            row.safe(),
            *safe,
            "{function} (checked {checked}, base live {live}): {row:?}"
        );
    }
    // A use after `base`'s release is a violation, not only Unknown.
    let after = &rows["find_after_release"];
    assert_eq!(after.status, AnalysisStatus::Unsafe, "{after:?}");
    assert!(
        after
            .kinds
            .iter()
            .any(|kind| kind.contains("UseAfterRelease")),
        "{after:?}"
    );
}
