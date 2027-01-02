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

//! Card **RULE36-SOURCEHOST-TYPEDHOST-UNIFY** — LLP64-safe integration suite
//! verifying exact formal return parity through the unified
//! `qcore_gateway_rule_api::TypedHost` capability (removing rule 36's
//! package-local `SourceHost`).
//!
//! All synthetic C declarations are LLP64-safe (`__SIZE_TYPE__`, `int`, no
//! plain `long`/`unsigned long` at contract positions, no `typedef enum`, no
//! hosted `#include` headers).

use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::sync::Arc;

use qcore_c_gateway::gateway_rules;
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, DerivedExtent, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, ResourceReturnMode, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_gateway_rule_api::traits::TypedReaderArm;
use qcore_gateway_rule_api::{Answer, Host, TypedHost, TypedReading};
use rule_35_literal_decay::ArrayMemberDecay;
use rule_36_exact_formal_return::source::{
    FormalReturnHost, FunctionReading, exact_formal_returns, inspect_body, object_pointer,
    original_formal,
};

const CHILD: &str = "RULE36_UNIFY_CHILD";

const CONTRACTS: &str = "\
module contract;\n\
\n\
extern fn u_alloc(n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_owned(nullable);\n\
};\n\
\n\
extern fn u_free(p: ptr<mut, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_released(p, nonnull);\n\
    ensures normal resource_return_none();\n\
};\n\
\n\
extern fn u_len(s: ptr<const, u8>) -> usize\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(s);\n\
    ensures normal resource_return_none();\n\
};\n\
\n\
extern fn u_copy(dst: ptr<mut, u8>, src: ptr<const, u8>, n: usize) -> ptr<mut, u8>\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(dst);\n\
    ensures normal resource_borrowed(src);\n\
    ensures normal resource_borrowed(n);\n\
    ensures normal resource_return_alias(dst, nonnull);\n\
};\n";

// LLP64-safe declarations: `__SIZE_TYPE__` matches Clang's target model on
// both LP64 Linux and LLP64 Windows MSVC; no plain `long`, no `typedef enum`,
// no hosted headers.
const DECLARATIONS: &str = "\
char *u_alloc(__SIZE_TYPE__ n);\n\
void u_free(void *p);\n\
__SIZE_TYPE__ u_len(const char *s);\n\
void *u_copy(void *restrict dst, const void *restrict src, __SIZE_TYPE__ n);\n";

const IDENTITY_WRAPPER: &str = "\
char *id_ptr(char *p) {\n\
    return p;\n\
}\n\
void w(void) {\n\
    char *p = u_alloc(16);\n\
    if (!p) return;\n\
    char *q = id_ptr(p);\n\
    if (q) u_len(q);\n\
    u_free(p);\n\
}\n";

const ONE_PATH_WRAPPER: &str = "\
char *pick_ptr(char *d, int flag) {\n\
    if (flag) {\n\
        return d;\n\
    }\n\
    return u_copy(d, \"a\", 1);\n\
}\n\
void w(char *s) {\n\
    char *p;\n\
    p = pick_ptr(s, 1);\n\
    u_len(p);\n\
}\n";

const TOP_CONST_WRAPPER: &str = "\
char *const_top(char *const p) {\n\
    return p;\n\
}\n\
void w(void) {\n\
    char *p = u_alloc(16);\n\
    if (!p) return;\n\
    char *q = const_top(p);\n\
    if (q) u_len(q);\n\
    u_free(p);\n\
}\n";

const SHADOWED_WRAPPER: &str = "\
char *shadowed_ptr(char *p, int flag) {\n\
    if (flag) {\n\
        char *p = 0;\n\
        return p;\n\
    }\n\
    return u_copy(p, \"a\", 1);\n\
}\n\
void w(char *s) {\n\
    char *p = shadowed_ptr(s, 1);\n\
    u_len(p);\n\
}\n";

const ADDR_TAKEN_WRAPPER: &str = "\
char *addr_ptr(char *p, int flag) {\n\
    char **pp = &p;\n\
    if (flag && pp) {\n\
        return p;\n\
    }\n\
    return u_copy(p, \"a\", 1);\n\
}\n\
void w(char *s) {\n\
    char *p = addr_ptr(s, 1);\n\
    u_len(p);\n\
}\n";

const CONST_MISMATCH_WRAPPER: &str = "\
char *mismatch_ptr(const char *p, int flag) {\n\
    if (flag) {\n\
        return (char *)p;\n\
    }\n\
    return 0;\n\
}\n\
void w(void) {\n\
    char *s = u_alloc(8);\n\
    if (!s) return;\n\
    char *p = mismatch_ptr(s, 1);\n\
    if (p) u_free(p);\n\
    else u_free(s);\n\
}\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "rule36_sourcehost_typedhost_unify.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent RULE36-SOURCEHOST-TYPEDHOST-UNIFY test: {reason}");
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

fn status_of(result: &UnrestrictedLegacyResult, function: &str) -> String {
    let summary = program(result)
        .functions
        .get(function)
        .unwrap_or_else(|| panic!("missing function `{function}`"));
    format!("{:?}", summary.status)
}

fn exact_summary(result: &UnrestrictedLegacyResult, function: &str) -> Option<DerivedExtent> {
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        return None;
    };
    certificate
        .summaries
        .iter()
        .find(|record| record.function == function)
        .and_then(|record| match record.contract.result {
            ResourceReturnMode::Derived { extent, .. } => Some(extent),
            _ => None,
        })
}

fn certified_result(
    result: &UnrestrictedLegacyResult,
    function: &str,
) -> Option<ResourceReturnMode> {
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        return None;
    };
    certificate
        .summaries
        .iter()
        .find(|record| record.function == function)
        .map(|record| record.contract.result)
}

fn diagnostics_of(result: &UnrestrictedLegacyResult, function: &str) -> Vec<String> {
    let summary = program(result)
        .functions
        .get(function)
        .unwrap_or_else(|| panic!("missing function `{function}`"));
    let mut keys = summary
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    keys
}

// ---------------------------------------------------------------------------
// Direct unified TypedHost capability tests (rule 35 + rule 36 on one host)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct UnifiedNode {
    kind: &'static str,
    attrs: Vec<(&'static str, &'static str)>,
    fields: Vec<(&'static str, UnifiedNode)>,
    ty: Option<&'static str>,
    children: Vec<UnifiedNode>,
    spelled: Option<Vec<&'static str>>,
    line: Option<usize>,
}

impl UnifiedNode {
    fn new(kind: &'static str) -> Self {
        Self {
            kind,
            ..Self::default()
        }
    }
    fn attr(mut self, key: &'static str, value: &'static str) -> Self {
        self.attrs.push((key, value));
        self
    }
    fn field(mut self, key: &'static str, value: UnifiedNode) -> Self {
        self.fields.push((key, value));
        self
    }
    fn typed(mut self, ty: &'static str) -> Self {
        self.ty = Some(ty);
        self
    }
    fn child(mut self, child: UnifiedNode) -> Self {
        self.children.push(child);
        self
    }
    fn spelled(mut self, tokens: &[&'static str], line: usize) -> Self {
        self.spelled = Some(tokens.to_vec());
        self.line = Some(line);
        self
    }
}

struct UnifiedHost {
    unbound: bool,
}

impl Host for UnifiedHost {
    type Token = (&'static str, usize);
    type Decision = ();
    type Statement = ();
    type Condition = ();
    type Node = UnifiedNode;

    fn token_text(token: &Self::Token) -> &str {
        token.0
    }
    fn token_line(token: &Self::Token) -> usize {
        token.1
    }
    fn refusal(_: &Self::Decision) -> Option<&str> {
        None
    }
}

impl TypedHost for UnifiedHost {
    fn node_kind(node: &UnifiedNode) -> &str {
        node.kind
    }
    fn node_attribute<'n>(node: &'n UnifiedNode, key: &str) -> Option<&'n str> {
        node.attrs
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| *v)
    }
    fn node_field<'n>(node: &'n UnifiedNode, key: &str) -> Option<&'n UnifiedNode> {
        node.fields
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, v)| v)
    }
    fn node_type(node: &UnifiedNode) -> Option<&str> {
        node.ty
    }
    fn node_children(node: &UnifiedNode) -> &[UnifiedNode] {
        &node.children
    }
    fn pointer_type(text: &str) -> bool {
        text.trim_end().ends_with('*')
            && !text.contains("volatile")
            && !text.contains("_Atomic")
            && !text.contains('(')
    }
}

impl FormalReturnHost for UnifiedHost {
    fn formal_unbound(&self, _: &str) -> bool {
        self.unbound
    }
    fn node_tokens(&self, node: &UnifiedNode) -> Option<Arc<Vec<String>>> {
        node.spelled
            .as_ref()
            .map(|tokens| Arc::new(tokens.iter().map(|t| (*t).to_owned()).collect()))
    }
    fn node_line(&self, node: &UnifiedNode) -> Option<usize> {
        node.line
    }
}

#[test]
fn single_typed_host_serves_both_rule_35_and_rule_36_fail_closed() {
    let host = UnifiedHost { unbound: true };

    // Rule 35 (`ArrayMemberDecay`) reads through the unified `TypedHost`.
    let member = UnifiedNode::new("MemberExpr").typed("unsigned int[4]");
    let decay = UnifiedNode::new("ImplicitCastExpr")
        .attr("castKind", "ArrayToPointerDecay")
        .child(member.clone());
    assert!(ArrayMemberDecay.reads(&host, &decay));
    assert_eq!(
        ArrayMemberDecay.ask(&host, &decay),
        Answer::admit(TypedReading::ElementAddress(&member))
    );

    // Rule 36 (`exact_formal_returns`, `original_formal`, `object_pointer`)
    // reads through the exact same `TypedHost` without a separate `SourceHost`.
    let parm_decl = UnifiedNode::new("ParmVarDecl")
        .attr("kind", "ParmVarDecl")
        .attr("name", "p")
        .attr("id", "p-1")
        .typed("char *");
    let ref_node = UnifiedNode::new("DeclRefExpr")
        .typed("char *const")
        .field("referencedDecl", parm_decl.clone());
    assert!(object_pointer::<UnifiedHost>(&ref_node));
    assert!(original_formal::<UnifiedHost>(&ref_node, "p", "p-1"));

    let fn_node = UnifiedNode::new("FunctionDecl")
        .child(parm_decl)
        .child(
            UnifiedNode::new("CompoundStmt").child(
                UnifiedNode::new("ReturnStmt")
                    .spelled(&["return", "p"], 1)
                    .child(
                        UnifiedNode::new("ImplicitCastExpr")
                            .typed("char *")
                            .attr("castKind", "LValueToRValue")
                            .child(ref_node.clone()),
                    ),
            ),
        );
    let formals = [Some("p".to_owned())];
    let pointer_formals = BTreeSet::from([0]);
    let body = [("return", 1), ("p", 1), (";", 1)];
    let confirmed = exact_formal_returns(
        &host,
        &FunctionReading::<UnifiedHost> {
            formals: &formals,
            pointer_formals: &pointer_formals,
            function: &fn_node,
            body: Some(&body),
        },
    );
    assert_eq!(confirmed, Some(BTreeMap::from([((1, "p".to_owned()), 0)])));

    // Negative controls: absent `referencedDecl`, disallowed cast, volatile
    // pointer, and shadowing declaration all fail closed.
    let no_field = UnifiedNode::new("DeclRefExpr").typed("char *");
    assert!(!original_formal::<UnifiedHost>(&no_field, "p", "p-1"));

    let bad_cast = UnifiedNode::new("ImplicitCastExpr")
        .typed("char *")
        .attr("castKind", "IntegralToPointer")
        .child(ref_node.clone());
    assert!(!original_formal::<UnifiedHost>(&bad_cast, "p", "p-1"));

    let volatile_ref = UnifiedNode::new("DeclRefExpr")
        .typed("char *volatile")
        .field(
            "referencedDecl",
            UnifiedNode::new("ParmVarDecl")
                .attr("kind", "ParmVarDecl")
                .attr("name", "p")
                .attr("id", "p-1"),
        );
    assert!(!object_pointer::<UnifiedHost>(&volatile_ref));
    assert!(!original_formal::<UnifiedHost>(&volatile_ref, "p", "p-1"));

    let mut names = BTreeMap::from([("p".to_owned(), "p-1".to_owned())]);
    let shadow = UnifiedNode::new("VarDecl")
        .attr("name", "p")
        .attr("id", "p-shadow");
    assert!(inspect_body::<UnifiedHost>(&shadow, &mut names, &mut BTreeSet::new()).is_none());
}

// ---------------------------------------------------------------------------
// End-to-end Clang/gateway parity tests through unified TypedHost
// ---------------------------------------------------------------------------

#[test]
fn unified_typed_host_certifies_positive_exact_formal_return_controls() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }

    let id = analyze(IDENTITY_WRAPPER);
    assert_eq!(exact_summary(&id, "id_ptr"), Some(DerivedExtent::Exact));
    assert_eq!(status_of(&id, "w"), "Safe");

    let one_path = analyze(ONE_PATH_WRAPPER);
    assert_eq!(
        exact_summary(&one_path, "pick_ptr"),
        Some(DerivedExtent::Exact)
    );
    assert_eq!(status_of(&one_path, "w"), "Safe");

    let top_const = analyze(TOP_CONST_WRAPPER);
    assert_eq!(
        exact_summary(&top_const, "const_top"),
        Some(DerivedExtent::Exact)
    );
    assert_eq!(status_of(&top_const, "w"), "Safe");
}

#[test]
fn unified_typed_host_refuses_negative_exact_formal_return_controls() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }

    let shadowed = analyze(SHADOWED_WRAPPER);
    assert_eq!(exact_summary(&shadowed, "shadowed_ptr"), None);
    assert_ne!(status_of(&shadowed, "w"), "Safe");

    let addr_taken = analyze(ADDR_TAKEN_WRAPPER);
    assert_eq!(exact_summary(&addr_taken, "addr_ptr"), None);
    assert_ne!(status_of(&addr_taken, "w"), "Safe");

    let mismatch = analyze(CONST_MISMATCH_WRAPPER);
    assert_eq!(exact_summary(&mismatch, "mismatch_ptr"), None);
    assert_ne!(status_of(&mismatch, "w"), "Safe");
}

#[test]
fn unified_typed_host_respects_rule_36_switch_off() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    let status = Command::new(std::env::current_exe().expect("the test binary"))
        .args([
            "child_rule_36_off_unify",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(CHILD, "child_rule_36_off_unify")
        .env(gateway_rules::RULES_OFF_VARIABLE, "36")
        .status()
        .expect("the child test runs");
    assert!(status.success(), "child_rule_36_off_unify failed: {status}");
}

#[test]
fn child_rule_36_off_unify() {
    if std::env::var(CHILD).ok().as_deref() != Some("child_rule_36_off_unify") {
        return;
    }
    assert!(gateway_rules::effective_off().contains("36"));

    let one_path = analyze(ONE_PATH_WRAPPER);
    assert_eq!(exact_summary(&one_path, "pick_ptr"), None);
    assert_eq!(status_of(&one_path, "w"), "Unknown");
    assert!(
        diagnostics_of(&one_path, "w")
            .iter()
            .any(|k| k.contains("call to uncontracted function") && k.contains("pick_ptr"))
    );

    let id = analyze(IDENTITY_WRAPPER);
    assert_eq!(exact_summary(&id, "id_ptr"), None);
    assert_eq!(
        certified_result(&id, "id_ptr"),
        Some(ResourceReturnMode::None)
    );
}
