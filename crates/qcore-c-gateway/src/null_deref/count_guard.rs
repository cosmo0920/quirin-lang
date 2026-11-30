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

//! Card NULL-COUNT-GUARD (gateway rule 105, a narrow count guard beside
//! rule 93): the null walk's count facts. A count is a local or formal of unsigned integer type
//! whose address is never taken; a guarded pointer is a tracked pointer
//! variable (rule 14k's tracked set, so also never address-taken). Neither
//! can be written by a call or a store through memory, so their facts survive
//! both; every write to either kills its facts.
//!
//! Three facts on a set of reaching paths:
//!
//! * `positive(n)`: `n > 0`, from the true arm of `n > 0`, `0 < n`, `n != 0`,
//!   `n` (a count in a boolean context), or of `e < n` / `n > e` compared in
//!   an unsigned type (an unsigned `e` is at least 0, so `e < n` gives
//!   `n > 0`);
//! * `zero(n)`: `n == 0`, from the false arm of those (except `e < n`) and
//!   the true arm of `n == 0`;
//! * `guard(n, p)`: `n == 0 || p != NULL`. It is never stated: it is what a
//!   join keeps when every joined state has `zero(n)`, `p` non-null or the
//!   guard itself (`if (n > 0 && p == NULL) return;` joins `zero(n)` with
//!   `p != NULL`). Its proofs are `p`'s non-null proofs on the joined states
//!   where `p` was non-null.
//!
//! When `positive(n)` holds where `guard(n, p)` does, a possibly-null `p` is
//! non-null by the guard's proofs and the positive test's line. Nothing else
//! is derived: an unmatched comparison (signed, a count read from memory, a
//! count whose address is taken) states no fact.
//!
//! **Rule 93 first.** A pointer carrying a well-formed mark (rule 93: an
//! entry mark of a `quant wellformed` formal, a `wellformed_result` value or
//! a reading of one) is rule 93's: rule 105 never derives its non-null, so
//! no check is proved by both rules and none by rule 105 where rule 93 holds
//! the fact. Rule 105's count comparison runs after the condition's own
//! reading, rule 93's included.

use std::collections::{BTreeMap, BTreeSet};

use qcore_core::null_deref::{Nullness, Proof};
use serde_json::Value;

use super::ast::kids;
use super::walk::Val;
use crate::typed_c_ast::kind;

/// The count facts of one set of reaching paths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    positive: BTreeSet<String>,
    zero: BTreeSet<String>,
    /// `(count, pointer)` -> the pointer's non-null proofs.
    guards: BTreeMap<(String, String), BTreeSet<Proof>>,
}

/// What one arm of a comparison states of a count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fact {
    Positive,
    Zero,
}

/// A comparison of a count: its declaration id and each arm's fact.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Comparison {
    pub(super) count: String,
    pub(super) on_true: Option<Fact>,
    pub(super) on_false: Option<Fact>,
}

/// An unsigned integer type spelling (desugared: `size_t` is `unsigned long`).
pub(super) fn is_unsigned(ty: &str) -> bool {
    let words = ty
        .split_whitespace()
        .filter(|w| !matches!(*w, "const" | "volatile"))
        .collect::<Vec<_>>();
    if ty.contains("volatile") {
        return false;
    }
    matches!(
        words.as_slice(),
        ["unsigned"]
            | ["unsigned", "char"]
            | ["unsigned", "short"]
            | ["unsigned", "int"]
            | ["unsigned", "long"]
            | ["unsigned", "long", "long"]
            | ["unsigned", "long", "int"]
            | ["unsigned", "short", "int"]
            | ["unsigned", "long", "long", "int"]
    )
}

fn ty(node: &Value) -> &str {
    node["t"].as_str().unwrap_or("")
}

/// Through parentheses and value-preserving implicit conversions.
fn bare(node: &Value) -> &Value {
    let mut node = node;
    loop {
        let next = match kind(node) {
            "ParenExpr" => kids(node).next(),
            "ImplicitCastExpr"
                if matches!(
                    node["castKind"].as_str(),
                    Some("LValueToRValue" | "IntegralCast" | "NoOp")
                ) =>
            {
                kids(node).next()
            }
            _ => None,
        };
        match next {
            Some(inner) => node = inner,
            None => return node,
        }
    }
}

/// The count a node reads, if it is exactly a count variable's value. A
/// count is unsigned, so every widening conversion keeps its value.
fn count_of(node: &Value, counts: &BTreeSet<String>) -> Option<String> {
    let node = bare(node);
    if kind(node) != "DeclRefExpr" {
        return None;
    }
    let id = node["referencedDecl"]["id"].as_str()?;
    counts.contains(id).then(|| id.to_owned())
}

fn is_zero_literal(node: &Value) -> bool {
    let node = bare(node);
    kind(node) == "IntegerLiteral" && node["value"].as_str() == Some("0")
}

/// The count comparison `node` is, if any (`node` stripped of parentheses).
pub(super) fn comparison(node: &Value, counts: &BTreeSet<String>) -> Option<Comparison> {
    // A count in a boolean context (C11 6.8.4.1p2: compared with 0).
    if let Some(count) = count_of(node, counts) {
        return Some(Comparison {
            count,
            on_true: Some(Fact::Positive),
            on_false: Some(Fact::Zero),
        });
    }
    match kind(node) {
        "ImplicitCastExpr" if node["castKind"] == "IntegralToBoolean" => {
            let count = count_of(kids(node).next()?, counts)?;
            Some(Comparison {
                count,
                on_true: Some(Fact::Positive),
                on_false: Some(Fact::Zero),
            })
        }
        "BinaryOperator" => {
            let mut parts = kids(node);
            let (lhs, rhs) = (parts.next()?, parts.next()?);
            let op = node["opcode"].as_str()?;
            let left = count_of(lhs, counts);
            let right = count_of(rhs, counts);
            // `n OP 0` / `0 OP n`, normalised to `n OP' 0`.
            let against_zero = match (&left, &right) {
                (Some(n), _) if is_zero_literal(rhs) => Some((n.clone(), op)),
                (_, Some(n)) if is_zero_literal(lhs) => Some((
                    n.clone(),
                    match op {
                        "<" => ">",
                        ">" => "<",
                        other => other,
                    },
                )),
                _ => None,
            };
            if let Some((count, op)) = against_zero {
                return match op {
                    ">" | "!=" => Some(Comparison {
                        count,
                        on_true: Some(Fact::Positive),
                        on_false: Some(Fact::Zero),
                    }),
                    "==" => Some(Comparison {
                        count,
                        on_true: Some(Fact::Zero),
                        on_false: Some(Fact::Positive),
                    }),
                    _ => None,
                };
            }
            // `e < n` / `n > e`, compared in an unsigned type: `e >= 0`.
            let unsigned = is_unsigned(ty(lhs)) && is_unsigned(ty(rhs));
            match (op, left, right) {
                ("<", _, Some(count)) | (">", Some(count), _) if unsigned => Some(Comparison {
                    count,
                    on_true: Some(Fact::Positive),
                    on_false: None,
                }),
                _ => None,
            }
        }
        _ => None,
    }
}

impl Counts {
    /// Whether the facts and `vars` entail `guard(count, pointer)`, and the
    /// pointer's non-null proofs when it is non-null here.
    fn entails(
        &self,
        vars: &BTreeMap<String, Val>,
        count: &str,
        pointer: &str,
    ) -> Option<BTreeSet<Proof>> {
        if let Some(Val {
            null: Nullness::NonNull(proofs),
            ..
        }) = vars.get(pointer)
        {
            return Some(proofs.clone());
        }
        if self.zero.contains(count) {
            return Some(BTreeSet::new());
        }
        self.guards
            .get(&(count.to_owned(), pointer.to_owned()))
            .cloned()
    }

    /// The facts on the union of two sets of reaching paths.
    pub(super) fn join(
        &self,
        vars: &BTreeMap<String, Val>,
        other: &Self,
        other_vars: &BTreeMap<String, Val>,
    ) -> Self {
        let non_null = |vars: &BTreeMap<String, Val>| {
            vars.iter()
                .filter(|(_, v)| v.null.is_non_null())
                .map(|(id, _)| id.clone())
                .collect::<Vec<_>>()
        };
        let mut candidates = self
            .guards
            .keys()
            .chain(other.guards.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        for (zeros, pointers) in [
            (&self.zero, non_null(other_vars)),
            (&other.zero, non_null(vars)),
        ] {
            for count in zeros {
                for pointer in &pointers {
                    candidates.insert((count.clone(), pointer.clone()));
                }
            }
        }
        let guards = candidates
            .into_iter()
            .filter_map(|(count, pointer)| {
                let a = self.entails(vars, &count, &pointer)?;
                let b = other.entails(other_vars, &count, &pointer)?;
                let proofs = a.union(&b).cloned().collect::<BTreeSet<_>>();
                // Both sides `zero(n)`: `zero(n)` itself is kept below.
                (!proofs.is_empty()).then_some(((count, pointer), proofs))
            })
            .collect();
        Self {
            positive: self
                .positive
                .intersection(&other.positive)
                .cloned()
                .collect(),
            zero: self.zero.intersection(&other.zero).cloned().collect(),
            guards,
        }
    }

    /// A write to the variable `id` (a count or a guarded pointer).
    pub(super) fn forget(&mut self, id: &str) {
        self.positive.remove(id);
        self.zero.remove(id);
        self.guards.retain(|(c, p), _| c != id && p != id);
    }

    /// Every fact forgotten (a label a backward `goto` reaches, an asm).
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    /// State `fact` of `count` on these paths, at the test on `line`; a
    /// positive count makes each guarded, possibly-null pointer non-null.
    pub(super) fn state(
        &mut self,
        vars: &mut BTreeMap<String, Val>,
        count: &str,
        fact: Fact,
        line: usize,
    ) {
        match fact {
            Fact::Zero => {
                self.positive.remove(count);
                self.zero.insert(count.to_owned());
            }
            Fact::Positive => {
                self.zero.remove(count);
                self.positive.insert(count.to_owned());
                let derived = self
                    .guards
                    .iter()
                    .filter(|((c, _), _)| c == count)
                    .map(|((_, p), proofs)| (p.clone(), proofs.clone()))
                    .collect::<Vec<_>>();
                for (pointer, proofs) in derived {
                    let Some(value) = vars.get(&pointer) else {
                        continue;
                    };
                    // Rule 93 holds every fact of a marked pointer.
                    if !matches!(value.null, Nullness::Maybe(_)) || value.mark.is_some() {
                        continue;
                    }
                    let mut proofs = proofs;
                    proofs.insert(Proof::Tested(line));
                    let ident = value.ident;
                    for (id, held) in vars.iter_mut() {
                        let same = *id == pointer || (ident.is_some() && held.ident == ident);
                        if same && matches!(held.null, Nullness::Maybe(_)) && held.mark.is_none() {
                            held.null = Nullness::NonNull(proofs.clone());
                        }
                    }
                }
            }
        }
    }
}

/// The written variable's declaration id, when `lhs` names a variable.
pub(super) fn written_variable(lhs: &Value) -> Option<&str> {
    let mut node = lhs;
    while kind(node) == "ParenExpr" {
        node = kids(node).next()?;
    }
    (kind(node) == "DeclRefExpr")
        .then(|| node["referencedDecl"]["id"].as_str())
        .flatten()
}
