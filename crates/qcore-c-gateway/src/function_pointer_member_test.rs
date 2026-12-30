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

//! Card **AG3-FUNCTION-POINTER-MEMBER-TEST**: truth and NULL tests of
//! function-pointer struct members in controlling expressions.
//!
//! A function pointer holds a code address, never a tracked resource custody
//! site. Reading one solely as a truth or NULL value in a condition
//! (`s->cb != NULL`, `s->cb == 0`, `s->cb`, `!s->cb`, `p && p->init`,
//! `s.cb != NULL`, `a->b->cb != NULL`) changes no abstract state and refines
//! no custody edge, while preserving every dereferenced base's and chain
//! link's obligation (a possibly-null or released base still fails closed or
//! reports use-after-release).
//!
//! Everything outside a truth/NULL test in a condition stays refused:
//! - calling through the member (`s->cb(...)`, rule 11p open call),
//! - assigning, copying, returning, or passing `s->cb` as a value,
//! - `volatile` or `_Atomic` function-pointer members,
//! - non-NULL comparisons or arithmetic (`s->cb == other->cb`, `s->cb == fn`).
//!
//! Lean parity: `proof/QCore/FunctionPointerMemberTest.lean`
//! (`proof/AuditFunctionPointerMemberTest.lean`).

use crate::borrowed_actual::UntrackedBases;
use crate::indirect_chain_access::AccessChain;
use crate::legacy_c::is_null_constant;
use crate::typed_field_access::{DeclaredType, FunctionTypes, TypedAccessModel};

/// Bounded number of member selections (`base->a->b->cb` has 3 selections,
/// matching `indirect_chain_access::CHAIN_SELECTION_LIMIT`).
const CHAIN_SELECTION_LIMIT: usize = 4;

/// The dereferenced bases and intermediate pointer chains of an admitted
/// function-pointer member truth/NULL test.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FunctionPointerTest {
    pub(crate) bases: Vec<String>,
    pub(crate) chains: Vec<AccessChain>,
}

/// Pure decision predicate mirroring `QCore.FunctionPointerMemberTest.admits`.
#[cfg(test)]
pub(crate) const fn admits(
    in_condition: bool,
    truth_or_null_shape: bool,
    is_function_pointer_field: bool,
    qualified: bool,
    is_call: bool,
) -> bool {
    in_condition && truth_or_null_shape && is_function_pointer_field && !qualified && !is_call
}

/// If `texts` is a truth or NULL test of an unqualified function-pointer
/// member of a complete non-union struct, return its dereferenced base and
/// chain obligations; otherwise `None`.
///
/// Admitted shapes (with arbitrary outer parentheses and leading `!`):
/// - `E`
/// - `!E`
/// - `E == N`, `E != N`, `N == E`, `N != E` where `N` is a NULL constant
///   (`NULL`, `nullptr`, `0`, `(void *)0`)
///
/// where `E` is `base->field`, `base.field`, or a bounded `->` chain of
/// `record_pointer_field` links ending in a `function_pointer_field`.
pub(crate) fn condition_test(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    untracked_bases: &UntrackedBases,
) -> Option<FunctionPointerTest> {
    let texts = strip_parentheses(texts);
    if let Some(rest) = texts.strip_prefix(&["!"]) {
        return condition_test(rest, model, types, untracked_bases);
    }
    if let Some(split) = top_level_equality(texts) {
        let (left, right) = (&texts[..split], &texts[split + 2..]);
        if is_null_constant(right) {
            return function_pointer_member_access(left, model, types, untracked_bases);
        }
        if is_null_constant(left) {
            return function_pointer_member_access(right, model, types, untracked_bases);
        }
        return None;
    }
    function_pointer_member_access(texts, model, types, untracked_bases)
}

/// The index of the unique top-level `==` or `!=` in `texts`, or `None`.
fn top_level_equality(texts: &[&str]) -> Option<usize> {
    let mut depth = 0usize;
    let mut found = None;
    for index in 0..texts.len() {
        match texts[index] {
            "(" => depth += 1,
            ")" => depth = depth.checked_sub(1)?,
            "=" | "!"
                if depth == 0
                    && texts.get(index + 1) == Some(&"=")
                    && (index == 0 || !matches!(texts[index - 1], "=" | "!" | "<" | ">")) =>
            {
                if found.is_some() {
                    return None;
                }
                found = Some(index);
            }
            _ => {}
        }
    }
    (depth == 0).then_some(found).flatten()
}

/// Match `root->f`, `root.f`, or `root->a->...->f` (bounded by
/// [`CHAIN_SELECTION_LIMIT`]) where every intermediate link is a
/// `record_pointer_field` and the terminal field is a
/// [`TypedAccessModel::function_pointer_field`].
fn function_pointer_member_access(
    texts: &[&str],
    model: &TypedAccessModel,
    types: &FunctionTypes,
    untracked_bases: &UntrackedBases,
) -> Option<FunctionPointerTest> {
    let texts = strip_parentheses(texts);
    let root = *texts.first()?;
    if !is_name(root) {
        return None;
    }
    let (mut field_index, mut tag, dereferenced_root) =
        if texts.get(1) == Some(&"-") && texts.get(2) == Some(&">") {
            let Some(DeclaredType::RecordPointer(tag)) = types.declared_type(root) else {
                return None;
            };
            (3usize, tag.clone(), true)
        } else if texts.get(1) == Some(&".") {
            let Some(DeclaredType::Record(tag)) = types.declared_type(root) else {
                return None;
            };
            (2usize, tag.clone(), false)
        } else {
            return None;
        };

    let mut links = Vec::new();
    loop {
        let field = *texts.get(field_index)?;
        if !is_name(field) {
            return None;
        }
        let after = field_index + 1;
        if after == texts.len() {
            if !model.function_pointer_field(&tag, field) {
                return None;
            }
            let bases = if dereferenced_root {
                vec![root.to_owned()]
            } else {
                Vec::new()
            };
            let chains = if links.is_empty() {
                Vec::new()
            } else {
                vec![AccessChain {
                    root_never_bound: untracked_bases.never_bound(root),
                    root_bound_untracked: false,
                    root_untracked_only: false,
                    root: root.to_owned(),
                    dereferenced_root,
                    links,
                    member: field.to_owned(),
                }]
            };
            return Some(FunctionPointerTest { bases, chains });
        }
        if texts.get(after) == Some(&"-") && texts.get(after + 1) == Some(&">") {
            let pointee = model.record_pointer_field(&tag, field)?;
            links.push(field.to_owned());
            if links.len() + 1 > CHAIN_SELECTION_LIMIT {
                return None;
            }
            tag = pointee.to_owned();
            field_index = after + 2;
            continue;
        }
        // Any trailing token (`(`, `[`, `.`, `+`, etc.) is not a bare
        // function-pointer member truth test.
        return None;
    }
}

fn strip_parentheses<'a>(mut texts: &'a [&'a str]) -> &'a [&'a str] {
    while texts.len() >= 2 && texts[0] == "(" && texts[texts.len() - 1] == ")" {
        let mut depth = 0usize;
        let mut wraps_all = true;
        for (index, token) in texts.iter().enumerate() {
            match *token {
                "(" => depth += 1,
                ")" => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && index + 1 < texts.len() {
                        wraps_all = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps_all && depth == 0 {
            texts = &texts[1..texts.len() - 1];
        } else {
            break;
        }
    }
    texts
}

fn is_name(text: &str) -> bool {
    let mut bytes = text.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typed_field_access::FunctionTypes;

    fn words(source: &str) -> Vec<&str> {
        source.split_whitespace().collect()
    }

    fn setup(
        decls: &str,
        params: &str,
        body: &str,
    ) -> (TypedAccessModel, FunctionTypes, UntrackedBases) {
        let model = TypedAccessModel::read(&words(decls));
        let param_words = words(params);
        let body_words = words(body);
        let empty = std::collections::BTreeSet::new();
        let types = FunctionTypes::read(&model, &param_words, &body_words, &empty);
        let bases = crate::borrowed_actual::untracked_bases(
            &body_words,
            &empty,
            &qcore_schemas::contract::ResourceContracts::default(),
            &empty,
            &model,
            &types,
        );
        (model, types, bases)
    }

    #[test]
    fn admits_predicate_matches_lean_table() {
        for in_cond in [false, true] {
            for shape in [false, true] {
                for fp in [false, true] {
                    for qual in [false, true] {
                        for call in [false, true] {
                            let expected = in_cond && shape && fp && !qual && !call;
                            assert_eq!(admits(in_cond, shape, fp, qual, call), expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn admits_direct_and_typedef_function_pointer_truth_and_null_tests() {
        let decls = "typedef int ( * init_fn ) ( void * ) ; \
                     struct ops { void ( * cb ) ( int ) ; init_fn init ; int n ; } ; \
                     struct holder { struct ops * ops ; } ;";
        let (model, types, bases) = setup(
            decls,
            "struct ops * s , struct ops v , struct holder * h",
            "",
        );

        for expr in [
            "s - > cb",
            "! s - > cb",
            "! ( s - > cb )",
            "s - > cb ! = NULL",
            "s - > cb = = 0",
            "NULL ! = s - > cb",
            "0 = = s - > cb",
            "s - > cb ! = ( void * ) 0",
            "! ( s - > cb = = NULL )",
            "s - > init ! = NULL",
            "! s - > init",
        ] {
            let res = condition_test(&words(expr), &model, &types, &bases)
                .unwrap_or_else(|| panic!("expected admission for `{expr}`"));
            assert_eq!(res.bases, vec!["s"], "{expr}");
            assert!(res.chains.is_empty(), "{expr}");
        }

        // Value struct dot access carries no pointer dereference base.
        let dot = condition_test(&words("v . cb ! = NULL"), &model, &types, &bases)
            .expect("value struct dot test admitted");
        assert!(dot.bases.is_empty());
        assert!(dot.chains.is_empty());

        // Bounded chain access preserves root base and link chain.
        let chain = condition_test(&words("h - > ops - > cb ! = NULL"), &model, &types, &bases)
            .expect("chained function-pointer test admitted");
        assert_eq!(chain.bases, vec!["h"]);
        assert_eq!(chain.chains.len(), 1);
        assert_eq!(chain.chains[0].root, "h");
        assert_eq!(chain.chains[0].links, vec!["ops"]);
        assert_eq!(chain.chains[0].member, "cb");
    }

    #[test]
    fn refuses_non_null_comparisons_calls_qualifiers_and_non_fp_fields() {
        let decls = "typedef int ( * cb_t ) ( int ) ; \
                     struct s { \
                         void ( * cb ) ( int ) ; \
                         volatile void ( * vcb ) ( int ) ; \
                         _Atomic void ( * acb ) ( int ) ; \
                         volatile cb_t vtd ; \
                         _Atomic cb_t atd ; \
                         int n ; \
                     } ; \
                     union u { void ( * cb ) ( int ) ; } ;";
        let (model, types, bases) = setup(decls, "struct s * s , struct s * t , union u * u", "");

        for expr in [
            "s - > cb ( 1 )",
            "s - > cb = = t - > cb",
            "s - > cb ! = 1",
            "s - > cb + 1",
            "& s - > cb",
            "* s - > cb",
            "s - > vcb ! = NULL",
            "s - > acb ! = NULL",
            "s - > vtd ! = NULL",
            "s - > atd ! = NULL",
            "s - > n ! = 0",
            "u - > cb ! = NULL",
        ] {
            assert!(
                condition_test(&words(expr), &model, &types, &bases).is_none(),
                "expected refusal for `{expr}`"
            );
        }
    }
}
