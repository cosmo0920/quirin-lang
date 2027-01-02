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

//! Card **GATEWAY-RULE-API-RETURN-QUERY-FIRST-ROUTE** — LLP64-safe integration
//! suite verifying:
//!
//! 1. `qcore_gateway_rule_api::traits::ReturnQuery` accepts honest
//!    `origin: None, decided: None` for the first return route
//!    (`ExactFormalReturnRoute`, rule `36`) with no `usize::MAX` or dummy
//!    refusal placeholders.
//! 2. Return fallbacks fail closed (`Answer::Refuse`) when `decided` is `None`
//!    or (for origin-dependent fallbacks) when `origin` is `None`.
//! 3. End-to-end exact formal return parity through `analyze_unrestricted_c11`
//!    with LLP64-safe synthetic C declarations (`__SIZE_TYPE__`, no plain
//!    `long`/`unsigned long` at contract positions, no `typedef enum`, no
//!    hosted headers).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ContractTrust, DerivedExtent, LegacyDiagnosticKind, ResourceContracts,
    ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_gateway_rule_api::traits::{ReturnFallback, ReturnQuery, ReturnRoute, RulePackage};
use qcore_gateway_rule_api::{Answer, Host, consult};
use rule_36_exact_formal_return::{ExactFormalHost, ExactFormalReturnRoute};

const CONTRACTS: &str = "\
module contract;\n\
\n\
extern fn rq_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
\n\
extern fn rq_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
\n\
extern fn rq_copy(dst: ptr<mut, u8>, src: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(dst);\n\
    ensures normal resource_borrowed(src);\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_alias(dst, nonnull);\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` matches Clang's target model on
// both LP64 Linux and LLP64 Windows MSVC; no plain `long` at contract
// positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
char *rq_alloc(__SIZE_TYPE__ n);\n\
void rq_free(void *p);\n\
void *rq_copy(void *restrict dst, const void *restrict src, __SIZE_TYPE__ n);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "gateway_rule_api_return_query_first_route.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent GATEWAY-RULE-API-RETURN-QUERY-FIRST-ROUTE test: {reason}"
            );
            false
        }
    }
}

fn analyze(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

struct FirstRouteToyHost {
    derived: bool,
    observed_origin: Option<Option<usize>>,
    observed_has_decided: Option<bool>,
}

impl Host for FirstRouteToyHost {
    type Token = &'static str;
    type Decision = ();
    type Statement = String;
    type Condition = ();
    type Node = ();

    fn token_text(token: &Self::Token) -> &str {
        token
    }

    fn token_line(_: &Self::Token) -> usize {
        10
    }

    fn refusal(_: &Self::Decision) -> Option<&str> {
        None
    }
}

impl ExactFormalHost for FirstRouteToyHost {
    fn derived_result_cfg(&self) -> bool {
        self.derived
    }

    fn confirmed_formal_return(&self, name: &str, line: usize) -> Option<usize> {
        (name == "p" && line == 10).then_some(0)
    }

    fn lower_exact_formal_return(
        &mut self,
        query: &ReturnQuery<'_, Self>,
        parameter: usize,
    ) -> String {
        self.observed_origin = Some(query.origin);
        self.observed_has_decided = Some(query.decided.is_some());
        format!("exact-formal({},{parameter})", query.expression[0])
    }
}

struct OriginAndDecidedFallback;

impl RulePackage for OriginAndDecidedFallback {
    fn id(&self) -> &'static str {
        "11g"
    }
}

impl ReturnFallback<FirstRouteToyHost> for OriginAndDecidedFallback {
    fn ask(
        &self,
        _: &mut FirstRouteToyHost,
        query: &ReturnQuery<'_, FirstRouteToyHost>,
    ) -> Answer<String> {
        match (query.origin, query.decided) {
            (Some(origin), Some(decided)) if decided == "refused" => {
                Answer::admit(format!("fallback@{origin}"))
            }
            _ => Answer::Refuse,
        }
    }
}

#[test]
fn first_route_return_query_uses_honest_none_origin_and_decided() {
    let expr = ["p"];
    let query = ReturnQuery::<FirstRouteToyHost> {
        expression: &expr,
        line: 10,
        origin: None,
        decided: None,
    };
    assert_eq!(query.origin, None);
    assert_eq!(query.decided, None);

    let mut host = FirstRouteToyHost {
        derived: true,
        observed_origin: None,
        observed_has_decided: None,
    };
    let decided = consult(
        &[ExactFormalReturnRoute],
        |_| true,
        |_, route| ReturnRoute::ask(route, &mut host, &query),
    )
    .expect("rule 36 admits confirmed bare formal return with honest None fields");
    assert_eq!(decided.admission.lowering, "exact-formal(p,0)");
    assert_eq!(host.observed_origin, Some(None));
    assert_eq!(host.observed_has_decided, Some(false));

    // Switched off: refuses cleanly.
    let refused_off = consult(
        &[ExactFormalReturnRoute],
        |route| route.id() != rule_36_exact_formal_return::ID,
        |_, route| ReturnRoute::ask(route, &mut host, &query),
    );
    assert!(refused_off.is_none());

    // Outside derived-result CFG: refuses cleanly.
    let mut non_derived = FirstRouteToyHost {
        derived: false,
        observed_origin: None,
        observed_has_decided: None,
    };
    let refused_non_derived = consult(
        &[ExactFormalReturnRoute],
        |_| true,
        |_, route| ReturnRoute::ask(route, &mut non_derived, &query),
    );
    assert!(refused_non_derived.is_none());
}

#[test]
fn return_fallback_fails_closed_when_origin_or_decided_is_none() {
    let expr = ["p"];
    let refused_stmt = String::from("refused");
    let mut host = FirstRouteToyHost {
        derived: true,
        observed_origin: None,
        observed_has_decided: None,
    };

    // Missing both origin and decided -> Refuse.
    let q_none_none = ReturnQuery::<FirstRouteToyHost> {
        expression: &expr,
        line: 10,
        origin: None,
        decided: None,
    };
    assert!(
        consult(
            &[OriginAndDecidedFallback],
            |_| true,
            |_, fb| ReturnFallback::ask(fb, &mut host, &q_none_none),
        )
        .is_none()
    );

    // Missing origin only -> Refuse.
    let q_none_some = ReturnQuery::<FirstRouteToyHost> {
        expression: &expr,
        line: 10,
        origin: None,
        decided: Some(&refused_stmt),
    };
    assert!(
        consult(
            &[OriginAndDecidedFallback],
            |_| true,
            |_, fb| ReturnFallback::ask(fb, &mut host, &q_none_some),
        )
        .is_none()
    );

    // Missing decided only -> Refuse.
    let q_some_none = ReturnQuery::<FirstRouteToyHost> {
        expression: &expr,
        line: 10,
        origin: Some(42),
        decided: None,
    };
    assert!(
        consult(
            &[OriginAndDecidedFallback],
            |_| true,
            |_, fb| ReturnFallback::ask(fb, &mut host, &q_some_none),
        )
        .is_none()
    );

    // Both present -> admits with real origin, no placeholder.
    let q_some_some = ReturnQuery::<FirstRouteToyHost> {
        expression: &expr,
        line: 10,
        origin: Some(42),
        decided: Some(&refused_stmt),
    };
    let admitted = consult(
        &[OriginAndDecidedFallback],
        |_| true,
        |_, fb| ReturnFallback::ask(fb, &mut host, &q_some_some),
    )
    .expect("fallback admits when both origin and decided are present");
    assert_eq!(admitted.admission.lowering, "fallback@42");
}

#[test]
fn end_to_end_exact_formal_return_infers_alias_and_verifies_caller() {
    if !clang_available() {
        return;
    }

    // `id_ptr` exercises rule 36's first return route (`return p;`) and
    // infers an exact borrowed-formal alias summary, which `entry` uses to
    // copy and release an allocated buffer cleanly.
    let body = "\
char *id_ptr(char *p) {\n\
    return p;\n\
}\n\
int entry(const char *src) {\n\
    char *buf = rq_alloc(16);\n\
    if (!buf) {\n\
        return 0;\n\
    }\n\
    char *same = id_ptr(buf);\n\
    char *copied = rq_copy(same, src, 4);\n\
    rq_free(copied);\n\
    return 1;\n\
}\n";

    let result = analyze(body, "entry");
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("expected Safe with exact formal return summary, got {result:?}");
    };
    check_legacy_safety_certificate(&certificate)
        .expect("certificate for exact formal return caller checks");

    let record = certificate
        .summaries
        .iter()
        .find(|record| record.function == "id_ptr")
        .expect("id_ptr should have an inferred derived-result contract");
    assert_eq!(record.trust, ContractTrust::InferredValidated);
    assert_eq!(
        record.contract,
        ResourceFunctionContract::new(
            vec![ResourceParameterMode::Borrowed],
            ResourceReturnMode::Derived {
                parameter: 0,
                extent: DerivedExtent::Exact,
                nullable: false,
                const_dropped: false,
            },
        )
    );
}

#[test]
fn end_to_end_overwritten_formal_refuses_exact_formal_return() {
    if !clang_available() {
        return;
    }

    // Reassigning `p` before `return p;` must fail closed: rule 36 refuses
    // to infer an exact-formal summary, so the caller sees an uncontracted
    // call (`Unknown`), never `Safe`.
    let body = "\
char *mutated_ptr(char *p, char *q) {\n\
    p = q;\n\
    return p;\n\
}\n\
int entry(char *other) {\n\
    char *buf = rq_alloc(16);\n\
    if (!buf) {\n\
        return 0;\n\
    }\n\
    char *r = mutated_ptr(buf, other);\n\
    rq_free(buf);\n\
    return r != 0;\n\
}\n";

    let result = analyze(body, "entry");
    match result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => {
            let entry_summary = summary
                .functions
                .get("entry")
                .expect("entry function summary present");
            assert!(
                entry_summary.diagnostics.iter().any(|d| matches!(
                    &d.kind,
                    LegacyDiagnosticKind::Unsupported { description }
                        if description == "call to uncontracted function"
                )),
                "caller must fail closed with uncontracted call diagnostic: {:?}",
                entry_summary.diagnostics
            );
        }
        other => panic!("expected Unknown with partial summary for overwritten formal, got {other:?}"),
    }
}
