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

//! Card **GATEWAY-RULE-API-UNREPLACED-ARMS** — LLP64-safe integration suite
//! verifying registry-switch parity and fail-closed arm disabling for the
//! formerly compile-time arm constants:
//!
//! * `ENUM_ARM` (rule `10k`, `typed_access_path::enum_arm`)
//! * `ADDRESS_ARM`, `SCOPE_MATCH`, `ANONYMOUS_ENUM_ARM`, `RETURN_CONNECTIVES`
//!   (rule `10n`, `typed_position_shapes::rule_10n_arm` /
//!   `legacy_typed_residuals::typed_connective_return`)
//!
//! Because `QCORE_GATEWAY_RULES_OFF` is read once per process, each switched
//! scenario re-executes this test binary as a child process with
//! `QCORE_GATEWAY_RULES_OFF` set (`child_*` tests are no-ops unless
//! `GATEWAY_UNREPLACED_ARMS_CHILD` names them).
//!
//! All synthetic C declarations are LLP64-safe (`__SIZE_TYPE__`, `int`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`, no
//! hosted `#include` headers).

use std::collections::BTreeMap;
use std::process::Command;

use qcore_c_gateway::gateway_rules;
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_gateway_rule_api::{Off, Position, RulesOff, SwitchError, check_registry};

const CHILD: &str = "GATEWAY_UNREPLACED_ARMS_CHILD";

const CONTRACTS: &str = "\
module contract;\n\
\n\
extern fn x_use_ptr(p: ptr<mut, u8>, n: usize) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(p);\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_none();\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` matches Clang's target model on
// both LP64 Linux and LLP64 Windows MSVC; no plain `long` at contract
// positions, no `typedef enum`, no hosted headers.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ my_size_t;\n\
enum color_e { COLOR_RED = 0, COLOR_BLUE = 1 };\n\
struct inner_enum_s { enum color_e c; };\n\
struct with_enum_s { struct inner_enum_s *sub; };\n\
struct inner_s { int count; };\n\
struct with_addr_s { struct inner_s inner; };\n\
struct with_anon_s {\n\
    enum { ST_INIT = 0, ST_DONE = 1 } a;\n\
    enum { ST_A = 0, ST_B = 1 } b;\n\
};\n\
void x_use_ptr(void *p, my_size_t n);\n";

/// Rule `10k(4)` (`enum_arm`, formerly `ENUM_ARM`): frame-local address
/// pointer to a declared tagged `enum` (`enum color_e *cp = &c; *cp = ...`),
/// which requires `enum_arm()` to classify `enum color_e` as a scalar.
const FIXTURE_10K_ENUM: &str = "\
int f(void) {\n\
    enum color_e c = COLOR_RED;\n\
    enum color_e *cp = &c;\n\
    *cp = COLOR_BLUE;\n\
    return c == COLOR_BLUE;\n\
}";

/// Rule `10n(1)` (`rule_10n_arm`, formerly `ADDRESS_ARM`): `(&X)->f` read as
/// `X.f` through `typed_position_shapes::arrow_through_address`.
const FIXTURE_10N_ADDRESS: &str = "\
int f(struct with_addr_s *s) {\n\
    (&s->inner)->count = 1;\n\
    return 0;\n\
}";

/// Rule `10n(3)` (`rule_10n_arm`, formerly `ANONYMOUS_ENUM_ARM`): inline
/// anonymous enumeration member write requiring `anonymous_enum_member`.
const FIXTURE_10N_ANON_ENUM: &str = "\
int f(struct with_anon_s *s) {\n\
    s->a = ST_DONE;\n\
    return 0;\n\
}";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "gateway_rule_api_unreplaced_arms.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent GATEWAY-RULE-API-UNREPLACED-ARMS test: {reason}");
            false
        }
    }
}

/// Returns `None` for a rechecked `Safe` result, or `Some(diagnostics)` when
/// refused (`Unknown` / `Unsafe`).
fn analyze(body: &str) -> Option<Vec<String>> {
    let source = format!("{DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "f",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe result carries a certificate that rechecks");
            None
        }
        UnrestrictedLegacyResult::Unsafe(_) => Some(vec!["Unsafe".into()]),
        UnrestrictedLegacyResult::Unknown { partial, .. } => Some(
            partial
                .and_then(|summary| summary.functions.get("f").cloned())
                .map(|function| {
                    function
                        .diagnostics
                        .iter()
                        .map(|diagnostic| match &diagnostic.kind {
                            LegacyDiagnosticKind::Unsupported { description } => {
                                description.clone()
                            }
                            other => format!("{other:?}"),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        ),
    }
}

fn run_child(test: &str, list: &str) {
    let status = Command::new(std::env::current_exe().expect("the test binary"))
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, test)
        .env(gateway_rules::RULES_OFF_VARIABLE, list)
        .status()
        .expect("the child test runs");
    assert!(status.success(), "{test} with {list:?}: {status}");
}

fn is_child(test: &str) -> bool {
    std::env::var(CHILD).is_ok_and(|named| named == test)
}

#[test]
fn registry_contains_10k_and_10n_arm_entries_and_satisfies_laws() {
    if std::env::var_os(CHILD).is_some() {
        return;
    }
    assert_eq!(check_registry(gateway_rules::REGISTRY), Ok(()));

    let rule_10k = gateway_rules::REGISTRY
        .iter()
        .find(|entry| entry.id == "10k")
        .expect("rule 10k is registered");
    assert_eq!(rule_10k.off, Off::Refuses);
    assert_eq!(
        rule_10k
            .placements
            .iter()
            .map(|p| (p.position, p.arm, p.route))
            .collect::<Vec<_>>(),
        [(
            Position::TypedReader,
            Some("owner-aware-enum"),
            "typed_access_path::enum_arm"
        )]
    );

    let rule_10n = gateway_rules::REGISTRY
        .iter()
        .find(|entry| entry.id == "10n")
        .expect("rule 10n is registered");
    assert_eq!(rule_10n.off, Off::Refuses);
    assert_eq!(
        rule_10n
            .placements
            .iter()
            .map(|p| (p.position, p.arm, p.route))
            .collect::<Vec<_>>(),
        [
            (
                Position::TypedReader,
                Some("address-arrow-and-place"),
                "typed_position_shapes::arrow_through_address",
            ),
            (
                Position::TypedReader,
                Some("controlling-scope-match"),
                "typed_position_shapes::controlling_scope",
            ),
            (
                Position::TypedReader,
                Some("anonymous-enum-member"),
                "typed_position_shapes::anonymous_enum_member",
            ),
            (
                Position::ReturnFallback,
                Some("scalar-connective-return"),
                "legacy_typed_residuals::typed_connective_return",
            ),
        ]
    );

    let parsed = RulesOff::parse("10k,10n", gateway_rules::REGISTRY)
        .expect("10k and 10n are valid switchable rules");
    assert!(parsed.is_off("10k") && parsed.is_off("10n") && !parsed.is_off("35"));

    assert_eq!(
        RulesOff::parse("10n,32a", gateway_rules::REGISTRY),
        Err(SwitchError::NotSwitchable(vec!["32a".into()]))
    );
    let all_off = RulesOff::all(gateway_rules::REGISTRY);
    assert!(all_off.is_off("10k") && all_off.is_off("10n") && !all_off.is_off("32a"));
}

#[test]
fn identity_with_nothing_off_admits_10k_and_10n_fixtures() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    assert_eq!(gateway_rules::check().map(|off| off.is_empty()), Ok(true));
    assert!(gateway_rules::effective_off().is_empty());
    assert_eq!(analyze(FIXTURE_10K_ENUM), None);
    assert_eq!(analyze(FIXTURE_10N_ADDRESS), None);
    assert_eq!(analyze(FIXTURE_10N_ANON_ENUM), None);
}

#[test]
fn switching_10k_off_disables_enum_arm_and_leaves_10n_admitting() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    run_child("child_rule_10k_off", "10k");
}

#[test]
fn child_rule_10k_off() {
    if !is_child("child_rule_10k_off") {
        return;
    }
    let off = gateway_rules::check().expect("10k is registered");
    assert_eq!(off.ids().iter().collect::<Vec<_>>(), ["10k"]);
    assert!(
        analyze(FIXTURE_10K_ENUM).is_some(),
        "10k enum arm must fail closed when 10k is off"
    );
    assert_eq!(
        analyze(FIXTURE_10N_ADDRESS),
        None,
        "10n address arm stays admitting when only 10k is off"
    );
    assert_eq!(
        analyze(FIXTURE_10N_ANON_ENUM),
        None,
        "10n anonymous-enum arm stays admitting when only 10k is off"
    );
}

#[test]
fn switching_10n_off_disables_10n_arms_and_leaves_10k_admitting() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    run_child("child_rule_10n_off", "10n");
}

#[test]
fn child_rule_10n_off() {
    if !is_child("child_rule_10n_off") {
        return;
    }
    let off = gateway_rules::check().expect("10n is registered");
    assert_eq!(off.ids().iter().collect::<Vec<_>>(), ["10n"]);
    assert!(
        analyze(FIXTURE_10N_ADDRESS).is_some(),
        "10n address arm must fail closed when 10n is off"
    );
    assert!(
        analyze(FIXTURE_10N_ANON_ENUM).is_some(),
        "10n anonymous-enum arm must fail closed when 10n is off"
    );
    assert_eq!(
        analyze(FIXTURE_10K_ENUM),
        None,
        "10k enum arm stays admitting when only 10n is off"
    );
}

#[test]
fn switching_unrelated_rule_off_leaves_10k_and_10n_admitting() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    run_child("child_unrelated_off", "35");
}

#[test]
fn child_unrelated_off() {
    if !is_child("child_unrelated_off") {
        return;
    }
    assert_eq!(
        gateway_rules::effective_off()
            .into_iter()
            .collect::<Vec<_>>(),
        ["35"]
    );
    assert_eq!(analyze(FIXTURE_10K_ENUM), None);
    assert_eq!(analyze(FIXTURE_10N_ADDRESS), None);
    assert_eq!(analyze(FIXTURE_10N_ANON_ENUM), None);
}

#[test]
fn refused_switch_list_fails_closed_for_both_10k_and_10n() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    run_child("child_refused_list", "10n,no-such-rule");
}

#[test]
fn child_refused_list() {
    if !is_child("child_refused_list") {
        return;
    }
    let refusal = gateway_rules::check().expect_err("unknown id must be refused");
    assert!(refusal.to_string().contains("no-such-rule"), "{refusal}");
    let off = gateway_rules::effective_off();
    assert!(off.contains("10k") && off.contains("10n") && !off.contains("32a"));
    assert!(
        analyze(FIXTURE_10K_ENUM).is_some(),
        "10k enum arm must never be Safe under a refused list"
    );
    assert!(
        analyze(FIXTURE_10N_ADDRESS).is_some(),
        "10n address arm must never be Safe under a refused list"
    );
    assert!(
        analyze(FIXTURE_10N_ANON_ENUM).is_some(),
        "10n anonymous-enum arm must never be Safe under a refused list"
    );
}
