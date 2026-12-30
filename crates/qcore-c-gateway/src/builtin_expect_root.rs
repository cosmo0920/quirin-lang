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

//! Card **FQ-24** (follow-up K5-BUILTIN-EXPECT-ROOT-CLOSURE, rule 5b amended):
//! the custody closures read `__builtin_expect(E, K)` with a literal hint as
//! `E` itself.
//!
//! `likely(e)` and `unlikely(e)` expand to `__builtin_expect((e), 1)` and
//! `__builtin_expect((e), 0)`. The builtin is no callee: its value is `E` and
//! it evaluates nothing beyond its two actuals, and a literal `K` evaluates
//! nothing (`QCore.BuiltinExpectCondition`). Rule 5h already reads the
//! controlling expression so. The never-bound closures of rule 5b (the lexical
//! closure, the lexical `may_bind` and rule 10l's AST closure) treated the
//! builtin as an uncontracted callee instead and bound every variable of `E`,
//! so a formal read inside a `likely(…)` test (`rkts` in
//! `likely((rtmr = TAILQ_FIRST(&rkts->rkts_timers)) != NULL)`) failed rule
//! 5b's return premise. Here the wrapper is transparent to the three closures:
//! `E` is read where the call stood, exactly as the bare `(E)` is, so a call,
//! write, address or assignment inside `E` still binds what it binds bare.
//!
//! Only the exact wrapper is read: the callee `__builtin_expect` (not
//! `__builtin_expect_with_probability`), exactly two actuals and a hint that
//! is, through parentheses, one token of ASCII digits (the token readers, as
//! rule 5h's `parse`) or an `IntegerLiteral` through parentheses and implicit
//! casts (the AST reader). Every other spelling keeps the uncontracted-call
//! reading, which binds more (fail-closed). `QCore.BuiltinExpectRootClosure`;
//! the hint classes are bound by `tests/vectors/builtin_expect_root.vectors.json`.

use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// Whether `callee` is a declared 2-argument value-identity builtin whose
/// result is argument 0.
fn is_expect_callee(callee: &str) -> bool {
    crate::value_identity_builtins::is_two_arg_hint(callee)
}

/// The `)` matching the `(` at `open`, over parentheses and brackets.
fn close_of(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return (*text == ")").then_some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// Whether a hint's tokens are, through enclosing parentheses, exactly one
/// token of ASCII digits (rule 5h's admitted spelling).
pub(crate) fn literal_hint_spelling(mut hint: &[&str]) -> bool {
    while hint.len() > 2 && hint.first() == Some(&"(") && close_of(hint, 0) == Some(hint.len() - 1)
    {
        hint = &hint[1..hint.len() - 1];
    }
    matches!(hint, [literal] if !literal.is_empty() && literal.bytes().all(|byte| byte.is_ascii_digit()))
}

/// At `callee` (the index of a name followed by `(`): when the call is
/// `__builtin_expect ( E , K )` with a non-empty `E` and a literal hint `K`,
/// the index of its closing `)`. The closures then read the call's tokens as
/// a parenthesised `E`.
pub(crate) fn literal_hint_tokens(texts: &[&str], callee: usize) -> Option<usize> {
    if !texts.get(callee).copied().is_some_and(is_expect_callee)
        || texts.get(callee + 1) != Some(&"(")
    {
        return None;
    }
    let close = close_of(texts, callee + 1)?;
    let mut depth = 0usize;
    let mut comma = None;
    for (index, text) in texts.iter().enumerate().take(close).skip(callee + 2) {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            // A second top-level comma: `replace` answers the first.
            "," if depth == 0 && comma.replace(index).is_some() => return None,
            _ => {}
        }
    }
    let comma = comma?;
    (comma > callee + 2 && literal_hint_spelling(&texts[comma + 1..close])).then_some(close)
}

fn strip(mut node: &Value) -> &Value {
    while matches!(kind(node), "ParenExpr" | "ImplicitCastExpr") {
        match children(node).first() {
            Some(child) => node = child,
            None => break,
        }
    }
    node
}

/// Whether a hint actual is, through parentheses and implicit casts, an
/// integer literal (the AST's spelling of an effect-free constant).
pub(crate) fn literal_hint_node(hint: &Value) -> bool {
    kind(strip(hint)) == "IntegerLiteral"
}

/// Whether `call` is a `CallExpr` of `__builtin_expect` with exactly two
/// actuals whose hint is a literal: the AST closure then reads only the first
/// actual's own events.
pub(crate) fn literal_hint_call(call: &Value) -> bool {
    if kind(call) != "CallExpr" {
        return false;
    }
    let [callee, _operand, hint] = children(call) else {
        return false;
    };
    let callee = strip(callee);
    kind(callee) == "DeclRefExpr"
        && callee["referencedDecl"]["kind"].as_str() == Some("FunctionDecl")
        && callee["referencedDecl"]["name"]
            .as_str()
            .is_some_and(is_expect_callee)
        && literal_hint_node(hint)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tokens(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    /// A representative token spelling of each Lean `HintSpelling`.
    fn spelling(class: &str) -> &'static str {
        match class {
            "digits" => "( 1 )",
            "suffixedOrPrefixed" => "0L",
            "name" => "k",
            "effectful" => "f ( )",
            "other" => "( int ) 1",
            other => panic!("unknown HintSpelling `{other}`"),
        }
    }

    /// A representative AST node kind of each Lean `HintNode`.
    fn node(class: &str) -> &'static str {
        match class {
            "integerLiteral" => "IntegerLiteral",
            "name" => "DeclRefExpr",
            "call" => "CallExpr",
            "explicitCast" => "CStyleCastExpr",
            other => panic!("unknown HintNode `{other}`"),
        }
    }

    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/builtin_expect_root.vectors.json"
        ));
        let mut harness = vf.harness();
        let spellings = harness.assert_table(
            "hint_spelling",
            |row| literal_hint_spelling(&tokens(spelling(row.str("spelling")))),
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(spellings.len(), 5);
        let nodes = harness.assert_table(
            "hint_node",
            |row| {
                let hint = json!({"kind": "ImplicitCastExpr", "inner": [
                    {"kind": "ParenExpr", "inner": [{"kind": node(row.str("node"))}]}
                ]});
                literal_hint_node(&hint)
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(nodes.len(), 4);
        harness.finish();
    }

    #[test]
    fn only_the_exact_wrapper_is_read() {
        let read = |text: &str| literal_hint_tokens(&tokens(text), 0);
        assert_eq!(read("__builtin_expect ( ( x != 0 ) , 1 ) ;"), Some(9));
        assert_eq!(read("__builtin_expect ( ! ! ( x ) , ( 0 ) )"), Some(11));
        // An effectful, named or suffixed hint, a missing or third actual,
        // an empty operand, another builtin or an unbalanced list: refused.
        assert_eq!(read("__builtin_expect ( x , k )"), None);
        assert_eq!(read("__builtin_expect ( x , f ( ) )"), None);
        assert_eq!(read("__builtin_expect ( x , 1L )"), None);
        assert_eq!(read("__builtin_expect ( x )"), None);
        assert_eq!(read("__builtin_expect ( x , 1 , 2 )"), None);
        assert_eq!(read("__builtin_expect ( , 1 )"), None);
        assert_eq!(
            read("__builtin_expect_with_probability ( x , 1 , 0 )"),
            None
        );
        assert_eq!(read("__builtin_expect ( x , 1"), None);
    }

    #[test]
    fn the_ast_call_needs_the_builtin_and_a_literal() {
        let call = |name: &str, hint: &str| {
            json!({"kind": "CallExpr", "inner": [
                {"kind": "ImplicitCastExpr", "inner": [{"kind": "DeclRefExpr",
                    "referencedDecl": {"kind": "FunctionDecl", "name": name}}]},
                {"kind": "DeclRefExpr"},
                {"kind": hint}
            ]})
        };
        assert!(literal_hint_call(&call(
            "__builtin_expect",
            "IntegerLiteral"
        )));
        assert!(!literal_hint_call(&call("__builtin_expect", "DeclRefExpr")));
        assert!(!literal_hint_call(&call("f", "IntegerLiteral")));
        let short = json!({"kind": "CallExpr", "inner": [
            {"kind": "DeclRefExpr", "referencedDecl": {"kind": "FunctionDecl", "name": "__builtin_expect"}},
            {"kind": "IntegerLiteral"}
        ]});
        assert!(!literal_hint_call(&short));
    }
}
