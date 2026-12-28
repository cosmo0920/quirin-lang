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

//! The harness of the suites `declared_member_fill` and `declared_member_view`:
//! one body `w` over records with a declared counter (`users`) or a declared
//! cell protocol. `Safe` here is `Safe` over synthetic trusted declarations and
//! promotes nothing; an `Unsafe` is provisional.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

use super::verdict_lock;

pub const CONTRACTS: &str = "\
module contract;\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_fill(p: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(c); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(p, nonnull); };\n\
extern fn x_copy(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(d);\n\
           ensures normal resource_borrowed(s); ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_alias(d, nonnull); };\n\
extern fn x_new(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_sized(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_some(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_again(p: ptr<mut, u8>, n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(n); ensures normal resource_return_owned(nullable); };\n\
extern fn x_look(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_read(p: ptr<const, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_peek(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_init(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_written(t); ensures normal resource_return_none(); };\n\
extern fn x_keep(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_user_neutral(); ensures normal resource_return_none(); };\n\
extern fn x_use(t: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(t);\n\
           ensures normal resource_user_added(t, users); ensures normal resource_return_none(); };\n\
extern fn x_cells(c: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(c);\n\
           ensures normal resource_return_none();\n\
           quant cell #f: x_chan.n[0] |-> #fresh(descriptor) when #f.on == 1;\n\
           quant cell #f: x_port.fd |-> #fresh(descriptor) when #f.live == 1; };";

pub const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ x_size; void x_free(void *p); \
void *x_fill(void *p, int c, x_size n); void *x_copy(void *d, const void *s, x_size n); \
void *x_new(x_size n) __attribute__((malloc)); \
void *x_sized(x_size n) __attribute__((alloc_size(1))); void *x_some(x_size n); \
void *x_again(void *p, x_size n) __attribute__((alloc_size(2))); \
void x_look(void *p); void x_read(const void *p); void x_keep(void *p); \
struct x_task { int users; int other; }; void x_use(struct x_task *t); \
void x_peek(struct x_task *t); void x_init(struct x_task *t); \
struct x_chan { int n[2]; int on; int other; }; void x_cells(struct x_chan *c); \
struct x_hold { struct x_task *task; struct x_task in; struct x_task sub[2]; int n; }; \
struct x_box { struct x_chan ch; struct x_chan *cp; int other; }; \
struct x_plain { int off; int b; }; \
struct x_port { int z; union { int live; int raw; }; int fd; };";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "declared_member.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

pub fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent declared-member test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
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

/// The status and sorted diagnostic keys of `w`; reports each case to
/// `verdict_lock_matches`'s replay (a no-op elsewhere).
pub fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let measured = outcome_unrecorded(body);
    verdict_lock::record_running_case(
        &format!("{DECLARATIONS}\n{body}"),
        measured.0,
        measured.1.clone(),
    );
    measured
}

fn outcome_unrecorded(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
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
    (status, keys)
}

/// `statement` in a body over every record the rows name.
pub fn body(statement: &str) -> String {
    format!(
        "int w(struct x_task *t, struct x_task *o, struct x_hold *h, struct x_chan *p, \
         struct x_chan *q, struct x_box *c, struct x_plain *r, int k) {{ {statement} return 0; }}"
    )
}

/// Every row is measured before the test fails, so a failure lists all.
pub fn expect(sources: impl IntoIterator<Item = String>, status: &str, says: &str) {
    if !clang_available() {
        return;
    }
    let wrong = sources
        .into_iter()
        .filter_map(|source| {
            let (found, keys) = outcome(&source);
            let right = found == status
                && if says.is_empty() {
                    keys.is_empty()
                } else {
                    keys.iter().any(|key| key.contains(says))
                };
            (!right).then(|| format!("{source}: {found} {keys:?}"))
        })
        .collect::<Vec<_>>();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// [`expect`] over statements in [`body`].
pub fn expect_all(rows: &[&str], status: &str, says: &str) {
    expect(rows.iter().map(|row| body(row)), status, says);
}
