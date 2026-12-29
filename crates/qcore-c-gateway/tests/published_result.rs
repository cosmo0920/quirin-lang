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

//! Card O00-CHUNK-BACKEND-CONSTRUCTORS (gateway rule 126, contract
//! specification §C04.34): `resource_result_published(P, TAG.FIELD, CLOSER,
//! ...)` through the gateway on Clang's typed body.
//!
//! `opens(c, p)` stores its new object into `p->backend` before it can fail.
//! An admitted case carries no `published-result-undecided` diagnostic; a
//! refused case carries exactly the reason named, and is never `Safe`. The
//! whole diagnostic vector of every case is verdict locked.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_c_gateway::published_result::UNDECIDED;
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const PRELUDE: &str = "\
#define NULL ((void *)0)\n\
struct link { struct link *prev; struct link *next; };\n\
struct ctx { int n; struct link chunks; };\nstruct file { int fd; };\n\
struct chunk { int n; char tag[4]; char *name; struct file *backend; struct link head; };\n\
struct other { int n; struct file *backend; };\n\
void *malloc(__SIZE_TYPE__ size);\nvoid free(void *p);\n\
struct file *opens(struct ctx *c, struct chunk *p);\n\
int number(void);\nint looks(struct chunk *p);\nvoid closes(struct chunk *p);\n\
void links(struct link *entry, struct link *list);\nvoid unlinks(struct link *entry);\nint stranger(struct chunk *p);\nvoid ticks(struct ctx *c);\n";

const CONTRACTS: &str = "module contract;\n\
extern fn malloc(size: usize) -> ptr<mut, u8>\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_borrowed(size);\n    ensures normal resource_return_owned(nullable);\n};\n\
extern fn free(p: ptr<mut, u8>) -> unit\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_released(p, nullable);\n    ensures normal resource_return_none();\n};\n\
extern fn opens(c: ptr<mut, u8>, p: ptr<mut, u8>) -> ptr<mut, u8>\ncontract {\n    \
requires resource_contract_v1;\n    ensures normal resource_borrowed(c);\n    \
ensures normal resource_borrowed(p);\n    ensures normal resource_return_owned(nullable);\n    \
ensures normal resource_result_published(p, chunk.backend, closes);\n};\n\
extern fn number() -> i32\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_return_none();\n};\n\
extern fn looks(p: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_borrowed(p);\n    ensures normal resource_return_none();\n};\n\
extern fn closes(p: ptr<mut, u8>) -> unit\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_borrowed(p);\n    ensures normal resource_return_none();\n};\n\
extern fn links(entry: ptr<mut, u8>, list: ptr<mut, u8>) -> unit\ncontract {\n    \
requires resource_contract_v1;\n    ensures normal resource_borrowed(entry);\n    \
ensures normal resource_borrowed(list);\n    ensures normal resource_published(entry, list);\n    \
ensures normal resource_return_none();\n};\n\
extern fn unlinks(entry: ptr<mut, u8>) -> unit\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_borrowed(entry);\n    ensures normal resource_unpublished(entry);\n    \
ensures normal resource_return_none();\n};\n\
extern fn ticks(c: ptr<mut, u8>) -> unit\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_borrowed(c);\n    ensures normal resource_return_none();\n};\n";

/// The object's construction, which every body below shares.
const MAKES: &str = "    struct chunk *p;\n    struct file *b = NULL;\n\
    p = malloc(sizeof(struct chunk));\n    if (!p) { return NULL; }\n\
    p->n = 0;\n    p->backend = NULL;\n";
const FAILS: &str = "    if (!b) { free(p); return NULL; }\n";
const KEEPS: &str = "    p->backend = b;\n    return p;\n";

fn body(text: &str) -> String {
    format!("struct chunk *w(struct ctx *c, int k) {{\n{MAKES}{text}}}\n")
}

/// The refused cases that are `Safe` without the clause. Not each is a
/// violation: `calls-after-null` and `untested`, for example, are refused
/// because the rule does not decide them.
const HIDDEN: [&str; 14] = [
    "reads-the-member-after-null",
    "closes-after-null",
    "gives-the-object-away-after-null",
    "returns-the-object-after-null",
    "calls-after-null",
    "clears-the-member-after-null",
    "untested",
    "releases-the-result-and-keeps-the-member",
    "releases-the-result-after-the-store",
    "closes-after-the-store",
    "jumps",
    "stores-the-call-into-the-member",
    "returns-the-call",
    "a-parameters-object",
];

#[derive(Clone, Copy)]
enum Expected {
    /// No `published-result-undecided`.
    Admitted,
    /// `published-result-undecided`, for this reason only.
    Refused(&'static str),
    /// Refused before the rule is asked: the call's position is not lowered.
    NotLowered(&'static str),
}
use Expected::{Admitted, NotLowered, Refused};

/// Name, function text and what the gateway must say of it.
fn cases() -> Vec<(&'static str, String, Expected)> {
    let call = "    b = opens(c, p);\n";
    vec![
        (
            "constructor",
            body(&format!("{call}{FAILS}{KEEPS}")),
            Admitted,
        ),
        (
            "constructor-in-a-branch",
            body(&format!(
                "    if (k) {{ b = opens(c, p); }}\n{FAILS}{KEEPS}"
            )),
            Admitted,
        ),
        (
            "live-test-first",
            body(&format!(
                "{call}    if (b != NULL) {{ p->backend = b; return p; }}\n    free(p);\n    \
                 return NULL;\n"
            )),
            Admitted,
        ),
        (
            "unlinks-then-releases",
            body(&format!(
                "    links(&p->head, &c->chunks);\n{call}    if (b == NULL) {{ unlinks(&p->head); free(p); return NULL; }}\n{KEEPS}"
            )),
            Admitted,
        ),
        (
            "a-void-member",
            body(&format!("{call}{FAILS}{KEEPS}")),
            Admitted,
        ),
        (
            "looks-after-the-store",
            body(&format!(
                "{call}{FAILS}    p->backend = b;\n    ticks(c);\n    \
                 if (looks(p) == 1) {{ ticks(c); }} else {{ ticks(c); }}\n    return p;\n"
            )),
            Admitted,
        ),
        (
            "reads-the-member-after-null",
            body(&format!(
                "{call}    if (!b) {{ struct file *old = p->backend; int v = old->fd; free(p); \
                 return v ? NULL : NULL; }}\n{KEEPS}"
            )),
            Refused("after a null result, the member is used"),
        ),
        (
            "closes-after-null",
            body(&format!(
                "{call}    if (!b) {{ closes(p); free(p); return NULL; }}\n{KEEPS}"
            )),
            Refused("after a null result, the object is given to a function that releases"),
        ),
        (
            "gives-the-object-away-after-null",
            body(&format!(
                "{call}    if (!b) {{ looks(p); free(p); return NULL; }}\n{KEEPS}"
            )),
            Refused("after a null result, the object leaves this function's hands"),
        ),
        (
            "returns-the-object-after-null",
            body(&format!("{call}    if (!b) {{ return p; }}\n{KEEPS}")),
            Refused("after a null result, the object leaves this function's hands"),
        ),
        (
            "loses-the-object-after-null",
            body(&format!("{call}    if (!b) {{ return NULL; }}\n{KEEPS}")),
            Refused("after a null result, the function is left"),
        ),
        (
            "calls-after-null",
            body(&format!(
                "{call}    if (!b) {{ ticks(c); free(p); return NULL; }}\n{KEEPS}"
            )),
            Refused("after a null result, a function is called that could reach the object"),
        ),
        (
            "clears-the-member-after-null",
            body(&format!(
                "{call}    if (!b) {{ p->backend = NULL; closes(p); free(p); return NULL; }}\n\
                 {KEEPS}"
            )),
            Refused("after a null result, the member is written"),
        ),
        (
            "releases-the-object-twice",
            body(&format!(
                "{call}    if (!b) {{ free(p); free(p); return NULL; }}\n{KEEPS}"
            )),
            Refused("after the object is released on the null edge, the object is released"),
        ),
        (
            "untested",
            body(&format!("{call}    p->backend = b;\n    return p;\n")),
            Refused("before the result is tested, the member is written"),
        ),
        (
            "reads-the-member-before-the-test",
            body(&format!(
                "{call}    if (!p->backend) {{ free(p); return NULL; }}\n{KEEPS}"
            )),
            Refused("before the result is tested, the member is used"),
        ),
        (
            "releases-the-result-and-keeps-the-member",
            body(&format!("{call}{FAILS}    free(b);\n    return p;\n")),
            Refused("before the live result is stored into the member, the result is used"),
        ),
        (
            "does-not-store-the-live-result",
            body(&format!("{call}{FAILS}    return p;\n")),
            Refused("before the live result is stored into the member, the object leaves"),
        ),
        (
            "releases-the-result-after-the-store",
            body(&format!(
                "{call}{FAILS}    p->backend = b;\n    free(b);\n    closes(p);\n    free(p);\n    \
                 return NULL;\n"
            )),
            Refused("after the live result is stored into the member, the result is used"),
        ),
        (
            "closes-after-the-store",
            body(&format!(
                "{call}{FAILS}    p->backend = b;\n    closes(p);\n    return p;\n"
            )),
            Refused("after the live result is stored into the member, the object is given"),
        ),
        (
            "gives-the-object-to-a-stranger",
            body(&format!(
                "{call}{FAILS}    p->backend = b;\n    stranger(p);\n    return p;\n"
            )),
            Refused("the object is given to a function no declaration in force states"),
        ),
        (
            "releases-the-object-after-the-store",
            body(&format!(
                "{call}{FAILS}    p->backend = b;\n    free(p);\n    return NULL;\n"
            )),
            Refused("after the live result is stored into the member, the object is released"),
        ),
        (
            "opens-twice",
            body(&format!(
                "{call}{FAILS}    p->backend = b;\n    b = opens(c, p);\n{FAILS}{KEEPS}"
            )),
            Refused(
                "after the live result is stored into the member, the function is called again",
            ),
        ),
        (
            "opens-in-a-loop",
            body(&format!(
                "    while (k) {{ b = opens(c, p); k = 0; }}\n{FAILS}{KEEPS}"
            )),
            Refused("before the call, the object, its member or the result is copied"),
        ),
        (
            "copies-the-object",
            body(&format!(
                "    struct chunk *q = p;\n{call}    if (!b) {{ closes(q); free(p); return NULL; }}\n\
                 {KEEPS}"
            )),
            Refused("before the call, the object, its member or the result is copied"),
        ),
        (
            "takes-the-members-address",
            body(&format!(
                "    struct file **m = &p->backend;\n{call}    if (!b) {{ free(*m); free(p); \
                 return NULL; }}\n{KEEPS}"
            )),
            Refused("before the call, the object, its member or the result is copied"),
        ),
        (
            "takes-the-results-address",
            body(&format!(
                "    struct file **m = &b;\n{call}{FAILS}    p->backend = b;\n    free(*m);\n    \
                 return p;\n"
            )),
            Refused("before the call, the object, its member or the result is copied"),
        ),
        (
            "keeps-an-array-members-address",
            body(&format!(
                "    char *m = p->tag;\n{call}    if (!b) {{ m[0] = 0; free(p); return NULL; }}\n\
                 {KEEPS}"
            )),
            Refused("before the call, the object, its member or the result is copied"),
        ),
        (
            "jumps",
            body(&format!(
                "{call}    if (!b) {{ goto out; }}\n{KEEPS}out:\n    free(p);\n    return NULL;\n"
            )),
            Refused("the function has a jump or an assembly statement"),
        ),
        (
            "discards-the-result",
            body("    opens(c, p);\n    free(p);\n    return NULL;\n"),
            Refused("a call does not assign its result to a local name"),
        ),
        (
            "tests-the-call-itself",
            body(&format!(
                "    if (!(b = opens(c, p))) {{ free(p); return NULL; }}\n{KEEPS}"
            )),
            NotLowered("unmodeled call, aggregate or indirect access in branch condition"),
        ),
        (
            "nests-a-call-in-the-arguments",
            body(&format!(
                "    b = opens(looks(p) ? c : c, p);\n{FAILS}{KEEPS}"
            )),
            Refused("another argument of the call is itself a call"),
        ),
        (
            "an-integer-result",
            body(
                "    __SIZE_TYPE__ v;\n    v = (__SIZE_TYPE__)opens(c, p);\n    \
                 if (!v) { free(p); return NULL; }\n    p->backend = (struct file *)v;\n    \
                 return p;\n",
            ),
            Refused("the result is not kept in a local pointer"),
        ),
        (
            "a-narrowed-test",
            body(&format!(
                "{call}    if (!(char)(__SIZE_TYPE__)b) {{ free(p); return NULL; }}\n{KEEPS}"
            )),
            Refused("before the result is tested, the result is used"),
        ),
        (
            "a-volatile-result",
            format!(
                "struct chunk *w(struct ctx *c, int k) {{\n    struct file *volatile b;\n    \
                 struct chunk *p;\n    p = malloc(sizeof(struct chunk));\n    \
                 if (!p) {{ return NULL; }}\n{call}{FAILS}{KEEPS}}}\n"
            ),
            Refused("the result is not kept in a local pointer"),
        ),
        (
            "stores-the-call-into-the-member",
            body(
                "    p->backend = opens(c, p);\n    if (!p->backend) { free(p); return NULL; }\n    \
                 return p;\n",
            ),
            Refused("a call does not assign its result to a local name"),
        ),
        (
            "gives-the-call-to-a-release",
            body("    free(opens(c, p));\n    free(p);\n    return NULL;\n"),
            NotLowered(
                "nested call `opens` inside a modeled call is outside the resource projection",
            ),
        ),
        (
            "returns-the-call",
            "struct file *w(struct ctx *c, struct chunk *p) {\n    return opens(c, p);\n}\n"
                .to_owned(),
            Refused("a call does not assign its result to a local name"),
        ),
        (
            "a-parameters-object",
            format!(
                "int w(struct ctx *c, struct chunk *p) {{\n    struct file *b;\n{call}    \
                 if (!b) {{ return -1; }}\n    p->backend = b;\n    return 0;\n}}\n"
            ),
            Refused("the parameter's object is not named by a local of this function"),
        ),
        (
            "a-static-result",
            format!(
                "struct chunk *w(struct ctx *c, int k) {{\n    static struct file *b;\n    \
                 struct chunk *p;\n    p = malloc(sizeof(struct chunk));\n    \
                 if (!p) {{ return NULL; }}\n{call}{FAILS}{KEEPS}}}\n"
            ),
            Refused("the result is not kept in a local pointer"),
        ),
        (
            "another-record",
            "int w(struct ctx *c, int k) {\n    struct other *p;\n    struct file *b;\n    \
                 p = malloc(sizeof(struct other));\n    if (!p) { return -1; }\n    \
                 b = opens(c, (struct chunk *)p);\n    if (!b) { free(p); return -1; }\n    \
                 p->backend = b;\n    free(p);\n    return 0;\n}\n"
                .to_owned(),
            Refused("the parameter's object is not named by a `struct chunk *`"),
        ),
    ]
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

fn load(text: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "published_result.qv".to_owned(),
        text.to_owned(),
    )]))
    .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn measure(name: &str, text: &str) -> (String, AnalysisStatus, Vec<String>) {
    measure_with(name, text, CONTRACTS)
}

fn measure_with(name: &str, text: &str, contracts: &str) -> (String, AnalysisStatus, Vec<String>) {
    let source = if name == "a-void-member" {
        // ChunkIO's own member type; the store of the result is then outside
        // the resource projection, with or without the published result.
        format!("{PRELUDE}{text}").replace("struct file *", "void *")
    } else {
        format!("{PRELUDE}{text}")
    };
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &load(contracts),
    )
    .unwrap_or_else(|error| panic!("the case is rejected by Clang: {error:?}\n{text}"));
    let summary = match &result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        }
        | UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        other => panic!("expected an analyzable summary: {other:?}"),
    };
    let row = &summary.functions["w"];
    let reasons = row
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("{}:unsupported: {description}", diagnostic.line)
            }
            other => format!("{}:{other:?}", diagnostic.line),
        })
        .collect();
    (source, row.status, reasons)
}

#[test]
fn every_case_is_decided_as_named() {
    if !clang_available() {
        return;
    }
    let mut wrong = Vec::new();
    for (name, text, expected) in cases() {
        let (_, status, reasons) = measure(name, &text);
        let held = reasons
            .iter()
            .filter(|reason| reason.contains(UNDECIDED))
            .collect::<Vec<_>>();
        let right = match expected {
            Admitted => held.is_empty(),
            NotLowered(reason) => {
                status != AnalysisStatus::Safe && reasons.iter().any(|text| text.contains(reason))
            }
            Refused(reason) => {
                status != AnalysisStatus::Safe
                    && !held.is_empty()
                    && held.iter().all(|text| text.contains(reason))
            }
        };
        if !right {
            wrong.push(format!("{name}: {status:?} {reasons:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The clause is load-bearing: without it, the same declaration makes callers
/// `Safe` that read the invalid member, hand it on, or keep a member that
/// points to a released object.
#[test]
fn without_the_clause_the_same_callers_are_safe() {
    if !clang_available() {
        return;
    }
    let clause = "    ensures normal resource_result_published(p, chunk.backend, closes);\n";
    assert_eq!(CONTRACTS.matches(clause.trim_start()).count(), 1);
    let without = CONTRACTS.replace(clause, "");
    let mut hidden = Vec::new();
    for (name, text, expected) in cases() {
        if matches!(expected, Refused(_))
            && measure_with(name, &text, &without).1 == AnalysisStatus::Safe
        {
            hidden.push(name);
        }
    }
    assert_eq!(hidden, HIDDEN);
}

/// Every case's status and whole diagnostic vector.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let mut session = verdict_lock::VerdictLockSession::new("published_result");
    for (name, text, _) in cases() {
        let (source, status, reasons) = measure(name, &text);
        session.record(
            name,
            "w",
            "published-result",
            verdict_lock::canonical_lf_sha256(CONTRACTS),
            &source,
            format!("{status:?}"),
            reasons,
        );
    }
    session.verify_or_emit(include_str!("locks/published_result.verdicts.lock"));
}
