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

//! Card **RSCM-VALUE-IDENTITY-BUILTINS**: shared reader for compiler
//! value-identity builtins whose result is the value of argument
//! `result_is_argument`, bound from `quirin-provider-shared`'s literal-fact
//! module `language/value_identity_builtins.qv` instead of scattered
//! `__builtin_expect` / `__builtin_expect_with_probability` name checks across
//! gateway modules.
//!
//! The binding is `qcore_contract::value_identity::DeclaredValueIdentity`
//! (`QCore.ValueIdentityBinding`), total or refused: a refused binding admits
//! no builtin (fail-closed), and any undeclared callee is never unwrapped.

use std::sync::OnceLock;

use serde_json::Value;

use qcore_contract::value_identity::DeclaredValueIdentity;

use crate::typed_c_ast::{children, kind};

/// `quirin-provider-shared`'s value-identity builtin declarations. The module
/// is the provider's reviewed text; its digest is checked against that crate's
/// `contract-inventory.lock` by the tests.
pub const SHARED_VALUE_IDENTITY_BUILTINS: &str = include_str!(
    "../../../providers/quirin-provider-shared/contracts/language/value_identity_builtins.qv"
);

/// The logical path of [`SHARED_VALUE_IDENTITY_BUILTINS`] in
/// `quirin-provider-shared`.
pub const SHARED_VALUE_IDENTITY_BUILTINS_MODULE: &str = "language/value_identity_builtins.qv";

/// The production binding: `quirin-provider-shared`'s module alone.
#[must_use]
pub fn declared() -> &'static DeclaredValueIdentity {
    static DECLARED: OnceLock<DeclaredValueIdentity> = OnceLock::new();
    DECLARED.get_or_init(|| DeclaredValueIdentity::from_modules(&[SHARED_VALUE_IDENTITY_BUILTINS]))
}

/// Whether `callee` is a declared 2-argument value-identity builtin whose
/// result is argument 0 (e.g. `__builtin_expect`).
#[must_use]
pub fn is_two_arg_hint(callee: &str) -> bool {
    declared().is_two_arg_first_result(callee)
}

/// The 0-based argument index whose value is returned by `callee`, if `callee`
/// is a declared value-identity builtin (e.g. `__builtin_expect` or
/// `__builtin_expect_with_probability`). Returns `None` for any undeclared
/// callee (fail-closed).
#[must_use]
pub fn result_arg_index(callee: &str) -> Option<usize> {
    declared().result_arg(callee)
}

/// Whether `callee` is a declared value-identity builtin whose declared arity
/// is not 2 (e.g. `__builtin_expect_with_probability`).
#[must_use]
pub fn is_non_two_arg_builtin(callee: &str) -> bool {
    declared().is_other_arity(callee)
}

fn strip_callee(mut node: &Value) -> &Value {
    while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") {
        match children(node).first() {
            Some(child) => node = child,
            None => break,
        }
    }
    node
}

/// If `node` is a Clang AST `CallExpr` invoking a declared 2-argument
/// value-identity builtin (`result_is_argument == 0, arity == 2`), return its
/// first argument node; otherwise `None` (fail-closed).
#[must_use]
pub(crate) fn unwrap_two_arg_call_ast(node: &Value) -> Option<&Value> {
    if kind(node) != "CallExpr" {
        return None;
    }
    let callee = children(node).first()?;
    let name = strip_callee(callee)["referencedDecl"]["name"].as_str()?;
    if !is_two_arg_hint(name) {
        return None;
    }
    children(node).get(1)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use qcore_contract::value_identity::ValueIdentityFact;

    /// Parity: the provider module binds exactly `__builtin_expect` (0/2) and
    /// `__builtin_expect_with_probability` (0/3).
    #[test]
    fn the_declared_builtins_match_the_former_names() {
        let bound = declared();
        assert_eq!(bound.refusal(), None);
        assert_eq!(bound.entries().len(), 2);
        assert_eq!(
            bound.fact("__builtin_expect"),
            Some(ValueIdentityFact {
                result_is_argument: 0,
                arity: 2,
            })
        );
        assert_eq!(
            bound.fact("__builtin_expect_with_probability"),
            Some(ValueIdentityFact {
                result_is_argument: 0,
                arity: 3,
            })
        );
        assert!(is_two_arg_hint("__builtin_expect"));
        assert!(!is_two_arg_hint("__builtin_expect_with_probability"));
        assert!(!is_non_two_arg_builtin("__builtin_expect"));
        assert!(is_non_two_arg_builtin("__builtin_expect_with_probability"));
        assert_eq!(result_arg_index("__builtin_expect"), Some(0));
        assert_eq!(
            result_arg_index("__builtin_expect_with_probability"),
            Some(0)
        );
    }

    /// The gateway reads the provider's reviewed text: its digest is the one
    /// `quirin-provider-shared`'s `contract-inventory.lock` records.
    #[test]
    fn the_value_identity_module_is_the_locked_one() {
        let lock: Value = serde_json::from_str(include_str!(
            "../../../providers/quirin-provider-shared/contract-inventory.lock"
        ))
        .unwrap();
        assert_eq!(lock["crate"], "quirin-provider-shared");
        assert_eq!(
            lock["files"][SHARED_VALUE_IDENTITY_BUILTINS_MODULE]["sha256"].as_str(),
            Some(
                qcore_schemas::digest::sha256_hex(SHARED_VALUE_IDENTITY_BUILTINS.as_bytes())
                    .as_str()
            )
        );
    }

    /// Fail-closed controls: unknown callees and refused bindings admit no
    /// value-identity unwrapping.
    #[test]
    fn unknown_callees_and_refused_bindings_fail_closed() {
        for unknown in ["", "likely", "unlikely", "foo", "__builtin_choose_expr"] {
            assert!(!is_two_arg_hint(unknown), "{unknown}");
            assert!(!is_non_two_arg_builtin(unknown), "{unknown}");
            assert_eq!(result_arg_index(unknown), None, "{unknown}");
        }
        let refused = DeclaredValueIdentity::from_modules(&[
            SHARED_VALUE_IDENTITY_BUILTINS,
            SHARED_VALUE_IDENTITY_BUILTINS,
        ]);
        assert_eq!(refused.refusal(), Some("value-identity-duplicate"));
        assert_eq!(refused.result_arg("__builtin_expect"), None);
        assert!(!refused.is_two_arg_first_result("__builtin_expect"));
        assert!(!refused.is_other_arity("__builtin_expect_with_probability"));
    }

    #[test]
    fn unwrap_two_arg_call_ast_only_unwraps_declared_two_arg_builtins() {
        let call = |name: &str| {
            json!({
                "kind": "CallExpr",
                "inner": [
                    {"kind": "ImplicitCastExpr", "inner": [{
                        "kind": "DeclRefExpr",
                        "referencedDecl": {"kind": "FunctionDecl", "name": name}
                    }]},
                    {"kind": "DeclRefExpr", "id": "arg0"},
                    {"kind": "IntegerLiteral", "value": "1"}
                ]
            })
        };
        let expect_call = call("__builtin_expect");
        assert_eq!(
            unwrap_two_arg_call_ast(&expect_call).and_then(|v| v["id"].as_str()),
            Some("arg0")
        );
        let prob_call = call("__builtin_expect_with_probability");
        assert_eq!(unwrap_two_arg_call_ast(&prob_call), None);
        let unknown_call = call("custom_expect");
        assert_eq!(unwrap_two_arg_call_ast(&unknown_call), None);
    }
}
