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

//! Card **DECLARED-MEMBER-STORE-UNNAMED-RECORD**: storing an unnamed member
//! record (`dst->a = src->a;`, `rko_reply->rko_u.offset_commit = ...`) resolves
//! the inline `RecordDecl` via its `MemberExpr`'s `referencedMemberDecl`, so an
//! unnamed record without a declared counter or protocol cell does not undecide
//! the body's counts, while one that holds a declared counter or protocol cell
//! (directly or transitively) stays `Unknown`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_use(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_user_added(t, users); ensures normal resource_return_none(); };\n\
extern fn x_cells(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #f: x_chan.n[0] |-> #fresh(descriptor) when #f.on == 1; };";

const DECLARATIONS: &str = "\
void x_look(void *p); \
struct x_task { int users; int other; }; void x_use(struct x_task *t); \
struct x_chan { int n[2]; int on; int other; }; void x_cells(struct x_chan *c); \
struct x_cfg { \
    struct { int is_read_only; int is_default; int is_sensitive; } a; \
    struct { int v; } m1, m2; \
    union { \
        struct { int err; int count; } offset_commit; \
        int raw; \
    } rko_u; \
    struct { int x; } arr[2]; \
    union { int p; int q; } u; \
    struct { int users; } bad_users; \
    struct { struct { int users; } inner; } bad_nested; \
    struct { struct x_task task; } bad_task; \
    union { int users; int other; } bad_union; \
    struct { int users; } bad_arr[2]; \
    struct { struct x_chan ch; } bad_chan; \
    struct { union { struct x_chan ch; } inner; } bad_nested_chan; \
    struct { int *p; } ptr_bearing; \
    struct { int x; } *ptr; \
    struct { int users; } *bad_ptr; \
};";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "unnamed_record_store.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent unnamed-record-store test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn outcome(statement: &str) -> (&'static str, Vec<String>) {
    let source = format!(
        "{DECLARATIONS}\n\
         int w(struct x_cfg *dst, struct x_cfg *src, struct x_task *t) {{ {statement} return 0; }}"
    );
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            other => format!("{other:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or("")
                .to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&source, status, keys.clone());
    (status, keys)
}

fn mentions(keys: &[String], text: &str) -> bool {
    keys.iter().any(|key| key.contains(text))
}

#[test]
fn unnamed_member_record_without_declared_field_stays_safe() {
    if !clang_available() {
        return;
    }
    let cases = [
        "dst->a = src->a;",
        "(dst->a) = src->a;",
        "dst->m2 = src->m1;",
        "dst->rko_u.offset_commit = src->rko_u.offset_commit;",
        "dst->rko_u = src->rko_u;",
        "dst->arr[0] = src->arr[1];",
        "dst->u = src->u;",
        "*dst->ptr = *src->ptr;",
        "t->users++; dst->a = src->a; t->users--;",
        "t->users++; dst->rko_u.offset_commit = src->rko_u.offset_commit; t->users--;",
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|stmt| {
            let (status, keys) = outcome(stmt);
            (status != "Safe" || !keys.is_empty()).then(|| format!("{stmt}: {status} {keys:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn unnamed_member_record_holding_declared_counter_stays_unknown() {
    if !clang_available() {
        return;
    }
    let cases = [
        "dst->bad_users = src->bad_users;",
        "(dst->bad_users) = src->bad_users;",
        "dst->bad_nested = src->bad_nested;",
        "dst->bad_task = src->bad_task;",
        "dst->bad_union = src->bad_union;",
        "dst->bad_arr[0] = src->bad_arr[1];",
        "*dst->bad_ptr = *src->bad_ptr;",
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|stmt| {
            let (status, keys) = outcome(stmt);
            (status != "Unknown" || !mentions(&keys, "may overwrite a counter"))
                .then(|| format!("{stmt}: {status} {keys:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn unnamed_member_record_holding_declared_cell_stays_unknown() {
    if !clang_available() {
        return;
    }
    let cases = [
        "dst->bad_chan = src->bad_chan;",
        "dst->bad_nested_chan = src->bad_nested_chan;",
    ];
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|stmt| {
            let (status, keys) = outcome(stmt);
            (status != "Unknown" || !mentions(&keys, "(descriptor-cell-undecided)"))
                .then(|| format!("{stmt}: {status} {keys:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn unnamed_member_record_holding_pointer_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome("dst->ptr_bearing = src->ptr_bearing;");
    assert_eq!(status, "Unknown", "{keys:?}");
    assert!(
        !mentions(&keys, "may overwrite a counter")
            && !mentions(&keys, "(descriptor-cell-undecided)"),
        "pointer-bearing unnamed record is refused by CG14, not counter/cell store_reaches: {keys:?}"
    );
}

#[test]
fn unnamed_member_record_address_handed_to_callee_stays_sound() {
    if !clang_available() {
        return;
    }
    // Since DECLARED-MEMBER-FILL-EXTENT, passing `&dst->a` to an unbounded
    // callee `x_look` is also refused when the enclosing record `dst` holds
    // declared counter/cell fields (`bad_users`/`bad_chan`).
    for stmt in [
        "x_look(&dst->a);",
        "x_look(&dst->bad_users);",
        "x_look(&dst->bad_chan);",
    ] {
        let (status, keys) = outcome(stmt);
        assert_eq!(status, "Unknown", "{stmt}: {keys:?}");
        assert!(
            mentions(&keys, "argument 1 of x_look"),
            "{stmt} should trigger declared_member_fill: {keys:?}"
        );
    }
}

/// Every case above, replayed and pinned by `locks/unnamed_record_store.verdicts.lock`. The
/// inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "unnamed_record_store",
        "w",
        "unnamed_record_store",
        &verdict_lock::canonical_contracts_sha256(&[("unnamed_record_store.qv", CONTRACTS)]),
        &[
            (
                "unnamed_member_record_without_declared_field_stays_safe",
                unnamed_member_record_without_declared_field_stays_safe as fn(),
            ),
            (
                "unnamed_member_record_holding_declared_counter_stays_unknown",
                unnamed_member_record_holding_declared_counter_stays_unknown as fn(),
            ),
            (
                "unnamed_member_record_holding_declared_cell_stays_unknown",
                unnamed_member_record_holding_declared_cell_stays_unknown as fn(),
            ),
            (
                "unnamed_member_record_holding_pointer_stays_unknown",
                unnamed_member_record_holding_pointer_stays_unknown as fn(),
            ),
            (
                "unnamed_member_record_address_handed_to_callee_stays_sound",
                unnamed_member_record_address_handed_to_callee_stays_sound as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/unnamed_record_store.verdicts.lock"));
}
