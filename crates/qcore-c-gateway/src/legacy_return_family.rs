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

//! Card **W45-RETURN-EXPRESSION-FAMILIES**: two families of `return`
//! expression the position used to refuse ("unmodeled call, aggregate or
//! indirect access in return expression"), each lowered to what C evaluates
//! with the returned value's custody stated exactly.
//!
//! Both are consulted only from `Parser::return_expression_instruction`, after
//! every older route — the strict and pointer-leaf rules (constraint 5b), the
//! cast return (W44-LEAK-PIN-AUDIT), the W4 whole call, both B01 routes and
//! W43's refused-whole-call lowering — has declined, so no expression an older
//! route decides is decided by different code.
//!
//! # S — the scalar-result read
//!
//! `return E;` in a function whose **definition declares a scalar value
//! result** (an arithmetic or enumeration type, or a typedef the unit's
//! declaration reader resolves to one, with no pointer level:
//! [`TypedAccessModel::is_scalar_value_type`]). C converts `E` to that type
//! (C11 6.8.6.4p3), so the returned value is a number: **it carries no
//! custody**, and the exit escapes nothing (`NoOp`). What remains is the
//! evaluation of `E`, and the rule admits only an evaluation that is a *read*:
//!
//! * no call (a call-shaped `NAME (` of any kind refuses, `_Generic` and the
//!   builtins included), no brace, no assignment, no increment or decrement,
//!   no comma, no GNU `?:` and no unary `&`;
//! * a type operator (`sizeof`, `_Alignof`) only over a parenthesised type
//!   name of identifiers the reader resolves and that is never variably
//!   modified ([`TypedAccessModel::never_variably_modified`]), so the operand
//!   is not evaluated (C11 6.5.3.4p2). A pointer type name (`sizeof(void *)`)
//!   keeps the fixed type-query rule's refusal, which its own pins hold;
//! * no name that may hold a tracked descriptor is mentioned: an integer
//!   identity is custody, never data;
//! * every name `E` evaluates is **untracked** — one this body can never bind
//!   to a tracked identity (`UntrackedBases::never_bound`, card C02-P premise
//!   4, the reading the chain route's root obligation uses) — or a declared
//!   scalar. A read through an untracked root reads an object no reaching
//!   path bound, and a member of such an object is a place this function never
//!   names (C02-P premise 3), so the links of a chain below it carry no
//!   obligation. A directly dereferenced untracked root is still a base of the
//!   read node, so the flow check stands behind the syntactic premise: such a
//!   name can never be released by this body, so the check can refuse
//!   (`unknown_alias` on a possibly-null entry binding) but never accuse;
//! * a name the body **may** bind is admitted only as the root of exactly one
//!   dereference — `B -> F`, `B -> F . G`, `B [ I ]`, `* B` — that C evaluates
//!   unconditionally (not after a `?`, `&&` or `||` of its group). It is a
//!   **base** of the read node and keeps the typed access route's obligation
//!   in transfer: unbound, a non-null untracked binding, or exactly one known,
//!   non-null, live identity, else `unknown_alias`; a base settled on a
//!   released identity is a `use_after_release` candidate. The position
//!   premise is what keeps that accusation to paths C actually takes. Any
//!   other use of such a name — as a value, under a second dereference,
//!   inside a parenthesised operand — refuses.
//!
//! Card **RETURN-FAMILY-STAR-AFTER-UNRESOLVED-CAST** (gateway rule 74h): a
//! single `*` or `&` after a `)` is read by the group it closes. A group the
//! declaration reader resolves as a type ([`is_cast_group`]) is a cast; a
//! group rule 74f's one shared detector rules out (an argument list, a value
//! group, a declared object) is an operand; every other group is
//! **undecided** ([`Operator::Undecided`]), and family S keeps every refusal
//! and every base **either** reading raises: the `&` refusal, the starred
//! untracked base, and a may-bind root's one dereference counted under both
//! readings (`QCore.ReturnFamilyStarCast`).
//!
//! Card **RETURN-FAMILY-DEREF-THROUGH-RESOLVED-CAST** (gateway rule 74m): a
//! starred may-bind root counts its `*`s twice, once stopping at the nearest
//! cast group and once through every cast group (rule 12h's transparency),
//! and is admitted only when both counts are one. `(T) *q` is one
//! dereference; `*(T *)*q` and `*(T *)(U *)*q` are two and refuse;
//! `*(T *)q` dereferences the converted value and keeps its refusal
//! (`QCore.ReturnFamilyDerefCast`).
//!
//! Card **RETURN-FAMILY-STAR-OUTSIDE-ROOT-PARENTHESES** (gateway rule 74s): a
//! starred may-bind root is refused when a parenthesised group enclosing it
//! is dereferenced, by a `*` that may be unary before the group (read back
//! through parenthesised groups) or a `[` or `->` after it. `*(*q + 1)`,
//! `*(1 + *q)`, `*((T *)*q + 1)` and `(*q + 1)[0]` are second dereferences
//! and refuse; `*q`, `(*q)`, `*q + 1` and `(T) *q` keep their admission
//! (`QCore.ReturnFamilyStarOutside`).
//!
//! Card **RETURN-FAMILY-UNTRACKED-DEREF-THROUGH-CAST** (gateway rule 74r): an
//! untracked root is a starred base also when a `*` that may be unary reaches
//! it through opening parentheses and cast groups
//! ([`dereferenced_through_groups`]), so `*(T *)p` makes `p` a base as `*p`
//! does. The change only adds bases (`QCore.ReturnFamilyUntrackedDerefCast`).
//!
//! Card **RETURN-FAMILY-UNTRACKED-MEMBER-THROUGH-CAST** (gateway rule 74t): an
//! untracked root is a member or subscript base, and a `->` root, also when
//! `->` or `[` reaches it through closing parentheses whose groups hold only
//! opening parentheses and cast groups before it ([`accessed_through_groups`]),
//! so `((T *)p)->f`, `((T *)p)[i]` and `(p)->f` make `p` a base as `p->f` and
//! `p[i]` do. The change only adds bases and `->` roots
//! (`QCore.ReturnFamilyUntrackedMemberCast`).
//!
//! Card **RETURN-FAMILY-UNTRACKED-ACCESS-THROUGH-ARITHMETIC** (gateway rule
//! 74w): an untracked, non-scalar root is a base, and a `->` root, also when
//! `->`, `[` or a `*` that may be unary reaches it through a parenthesised
//! additive group as well as cast groups and parentheses
//! ([`accessed_through_arithmetic`]), so `(p + n)->f`, `(n + p)[i]`,
//! `((T *)p - n)->f` and `*(n + p)` make `p` a base. An access through a sum
//! whose other operands are not literals, declared scalars or `sizeof` of a
//! resolved type (`(p - q)->f`) refuses. Bases and `->` roots only grow and
//! the one new refusal is the expression's, so nothing admits more
//! (`QCore.ReturnFamilyUntrackedArithAccess`).
//!
//! Card **RETURN-FAMILY-UNTRACKED-REVERSED-SUBSCRIPT** (gateway rule 74y): C11
//! 6.5.2.1p2 makes `E1[E2]` `*((E1)+(E2))`, so the pointer may stand inside
//! the brackets. An untracked, non-scalar root filling a subscript's brackets
//! (through cast groups, parentheses and rule 74w's sums; [`subscript_index`])
//! is a base unless the subscripted operand is a declared pointer or array,
//! so `1[p]`, `n[p]`, `n[(T *)p]` and `n[p + k]` make `p` a base as `p[1]`
//! does; an undecided `a[b]` makes both bases. A may-bind root inside such
//! brackets refuses (`n[*q]` is a second dereference). Bases only grow and
//! the new refusals are the expression's, so nothing admits more
//! (`QCore.ReturnFamilyUntrackedReversedSubscript`).
//!
//! Card **RETURN-FAMILY-UNTRACKED-CONDITIONAL-ACCESS** (gateway rule 74x):
//! when `->`, `[` or a `*` that may be unary accesses a parenthesised
//! conditional, through cast groups, parentheses and classified additive
//! groups as rule 74w reads them, every untracked, non-scalar root of
//! **either** arm is a base, and a `->` root for `->`
//! ([`conditional_roots`]), so `(c ? p : q)->f`, `(0 ? p : q)->f`,
//! `*(c ? p : q)` and `((T *)(c ? p : q))[i]` make both `p` and `q` bases.
//! The condition is a read and is never decided. An arm the reader cannot
//! classify (a string, a unary `-`, a product) refuses. Bases and `->` roots
//! only grow and the one new refusal is the expression's, so nothing admits
//! more (`QCore.ReturnFamilyUntrackedConditionalAccess`).
//!
//! Card **RETURN-FAMILY-ARITH-WALK-CROSSES-CONDITIONAL** (gateway rule 82):
//! rule 74w's walk read a conditional group as the additive group around a
//! later term of an arm's sum (`(c ? 1 + p - n : a)->f`, `(c ? a : n +
//! p)[0]`) and refused. It now classifies such a group within the arm, the
//! arm's `?` or `:` standing in for the parentheses ([`arm_around`]); when
//! that is the only unclassified reading it returns
//! [`ArithmeticAccess::Arm`], and family S refuses unless rule 74x made the
//! root a base. A root in the condition and every other unclassified group
//! refuse as before (`QCore.ReturnFamilyArithWalkConditional`).
//!
//! Card **RETURN-FAMILY-CONDITIONAL-GROUP-WALK-NESTED**: rule 74x's
//! [`conditional_group_access`] widens a parenthesised conditional group with
//! the same loop and now classifies a crossed outer conditional group within
//! the outer arm ([`arm_around`]) as rule 82 does, returning
//! [`ArithmeticAccess::Arm`] when that is the only unclassified reading.
//! [`conditional_roots`] accepts `Arm` only when it already accepted an
//! enclosing outer conditional group (which read the outer arm through
//! [`arm_roots`]); a nested conditional in a condition or in an unclassified
//! outer arm keeps its refusal
//! (`QCore.ReturnFamilyConditionalGroupWalkNested`).
//!
//! Card **RETURN-FAMILY-CONDITIONAL-CONSTANT-PRUNING** (gateway rule 74z)
//! decides a conditional's condition when it is an integer constant
//! expression of literals and the integer operators that
//! `constant::constant_condition` evaluates exactly, and then drops the roots
//! of the arm C never evaluates (C11 6.5.15p4), so `(0 ? p : q)->f` makes
//! only `q` a base. Both arms are still classified, and an undecided
//! condition (a name, `sizeof`, a cast, a division by zero, an overflow)
//! keeps rule 74x's reading (`QCore.ReturnFamilyConditionalConstant`).
//!
//! Card **RETURN-FAMILY-UNTAKEN-ARM-DIRECT-BASES** extends rule 74z's
//! constant-conditional pruning by token position
//! ([`untaken_conditional_positions`]) to Family S's direct tests, rules
//! 74r/74t/74w/74y walks, and may-bind refusal alike. Every position strictly
//! inside an unevaluated arm of a conditional whose condition
//! `constant::constant_condition` decides is skipped as an identifier root,
//! so `0 ? p->n : q->n`, `(0 ? p->next : q)->n`, `1 ? q->n : p->n`, and a
//! may-bind root in an untaken arm (`0 ? m->n : q->n`) drop the unevaluated
//! arm's bases and may-bind refusal. Whenever the condition is undecided, or
//! a root lies in the evaluated arm, no base or refusal is lost; syntactic
//! refusals (calls, assignments, commas, unary `&`, unclassified 74x arms)
//! remain fail-closed (`QCore.ReturnFamilyUntakenArmDirectBases`).
//!
//! The read node is `IndirectScalarAccess` with no destination, no frame and
//! no chain: it changes no binding, status, marker or link, and adds only the
//! bases' obligations and the C02-P-ALIAS obligations of every `->` root. It
//! is not a new instruction, so `descriptor_custody::admits_descriptor_read`
//! needs no new arm (and no descriptor reaches it).
//!
//! A **pointer-valued** result is not family S (card
//! **W45-RETURN-POINTER-RESULT-READS**): `p->buf` is a load when `buf` is a
//! non-union, non-volatile, non-atomic object pointer member, an interior
//! address when `buf` is an array member (its decay), and `&p->f` is always an
//! interior address. Pointer loads through never-bound roots lower via the
//! typed return route (`typed_access_positions::StatementIndex::returned`) with
//! full base/chain dereference obligations and a custody-free exit (refusing
//! union, volatile/`_Atomic`, bound, released, and unchecked-NULL bases),
//! while interior addresses (`&B->F`, array decay `B->arr`) stay strictly
//! refused on the escape-free route and are validated only as `Derived`
//! bindings under `admit_derived_returns` (`derived_member_return`,
//! `QCore.ReturnPointerResultReads`).
//!
//! # K — a cast of a whole call
//!
//! `return ( T1 ) … ( Tn ) CALL ( ARGS );`, possibly parenthesised, with every
//! `Ti` a type name the reader resolves (so `(f)(x)`, a call of `f`, is never
//! read as a cast). The synthetic `PLACE = CALL ( ARGS );` is classified
//! exactly as card C-GATEWAY-RETURN-CALL-W4 classifies an uncast whole call:
//!
//! * a **refusal** is lowered to that refusal and a `NoOp` exit — card
//!   W43-RETURN-EXPRESSION's re-attribution, now under a cast. It decides
//!   nothing; the site counter is restored;
//! * an admitted call whose result is **`None`** carries nothing whatever the
//!   casts convert it to, and is taken as W4 takes it;
//! * an admitted **`Owned`** result is taken only when every cast targets a
//!   pointer type and the unit's own declaration of `CALL` returns an object
//!   pointer (`declared_abi::declares_object_pointer_result`): a
//!   pointer-to-pointer conversion designates the same object (C11
//!   6.3.2.3p7), so the exit escapes exactly the site the call created;
//! * with **no** cast (only parentheses) the answer is W4's own admission,
//!   derived results under `admit_derived_returns` included;
//! * every other classification — a `Reallocated` or `Derived` result under a
//!   cast, an `Owned` result under an integer cast, anything that is not the
//!   call into `PLACE` — keeps the return refusal, with the site counter
//!   restored.
//!
//! # Evaluation order
//!
//! Both families lower to one evaluation node before the exit node, at the
//! `return`'s own line, so every call and read of the expression happens
//! before the function returns, as C sequences it.
//!
//! The Lean model is `QCore.ReturnExpressionFamilies`; as for every gateway
//! module, the correspondence is maintained by review (constraint 28).

use std::cell::OnceCell;
use std::collections::BTreeSet;

use qcore_schemas::contract::ResourceReturnMode;

use super::{LegacyInstruction, Parser, Token, descriptor_custody, return_call};
use crate::typed_field_access::TypedAccessModel;

/// Facts about the enclosing function, read once from its definition.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FunctionFacts {
    /// The definition declares a scalar value result (family S's premise).
    pub(crate) scalar_result: bool,
}

impl FunctionFacts {
    /// Read `function`'s definition — the first `NAME ( … ) {`, the one
    /// `find_function_body` delimits — and classify its declared result.
    pub(crate) fn read(tokens: &[Token], function: &str, model: &TypedAccessModel) -> Self {
        let texts = tokens
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        Self {
            scalar_result: definition_result(&texts, function)
                .is_some_and(|specifiers| model.is_scalar_value_type(&specifiers)),
        }
    }
}

/// Words that end the backward walk over a definition's prefix: a
/// declaration's specifiers never continue past them, and a `typedef` prefix
/// is not a function definition's.
const PREFIX_WORDS_ENDING_A_WALK: &[&str] = &["typedef", "return"];

/// Attribute introducers whose parenthesised group carries no type.
const ATTRIBUTES: &[&str] = &["__attribute__", "__attribute", "__declspec"];

/// The specifier words of `function`'s definition, when the result has no
/// pointer level and the prefix is readable: walked backwards from the name
/// over identifiers and skipping attribute groups, and required to begin a
/// declaration (after `;`, `{`, `}` or at the start of the stream). `None`
/// for a pointer result, a declarator this walk does not read (a function
/// returning a function pointer, a K&R definition) and no definition.
pub(crate) fn definition_result<'a>(texts: &[&'a str], function: &str) -> Option<Vec<&'a str>> {
    let name = (0..texts.len()).find(|&index| {
        texts[index] == function
            && texts.get(index + 1) == Some(&"(")
            && close_of(texts, index + 1).is_some_and(|close| texts.get(close + 1) == Some(&"{"))
    })?;
    let mut words = Vec::new();
    let mut start = name;
    while start > 0 {
        let previous = texts[start - 1];
        if previous == ")" {
            let open = open_of(texts, start - 1)?;
            if open == 0 || !ATTRIBUTES.contains(&texts[open - 1]) {
                break;
            }
            start = open - 1;
            continue;
        }
        if previous == "*" {
            // A pointer result.
            return None;
        }
        if !super::is_identifier(previous) || PREFIX_WORDS_ENDING_A_WALK.contains(&previous) {
            break;
        }
        words.push(previous);
        start -= 1;
    }
    if start > 0 && !matches!(texts[start - 1], ";" | "{" | "}") {
        return None;
    }
    if words.is_empty() {
        return None;
    }
    words.reverse();
    Some(words)
}

fn close_of(texts: &[&str], open: usize) -> Option<usize> {
    let (opener, closer) = match *texts.get(open)? {
        "(" => ("(", ")"),
        "[" => ("[", "]"),
        _ => return None,
    };
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        if *text == opener {
            depth += 1;
        } else if *text == closer {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

fn open_of(texts: &[&str], close: usize) -> Option<usize> {
    let (opener, closer) = match *texts.get(close)? {
        ")" => ("(", ")"),
        "]" => ("[", "]"),
        _ => return None,
    };
    let mut depth = 0usize;
    for index in (0..=close).rev() {
        if texts[index] == closer {
            depth += 1;
        } else if texts[index] == opener {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

/// What family S needs to know about a name, from the parser's facts.
pub(crate) trait NameFacts {
    /// Never bound by this body to a tracked identity:
    /// `UntrackedBases::never_bound` (card C02-P premise 4), the reading the
    /// chain route's root obligation uses.
    fn untracked(&self, name: &str) -> bool;
    /// Declared a scalar by this function's declaration reader.
    fn declared_scalar(&self, name: &str) -> bool;
    /// `words` (identifiers, no `*`) name a type the reader resolves and that
    /// is never variably modified.
    fn type_name(&self, words: &[&str]) -> bool;
    /// Rule 74f's declared objects (`publication::value_names`): the formals,
    /// the body's declarations and the unit's file-scope objects, less every
    /// name a `typedef` spells. A `( name )` of one of them is an operand.
    fn objects(&self) -> &BTreeSet<String>;
    /// Rule 74y: declared by this function's declaration reader as a
    /// single-level pointer or an array (`FunctionTypes::pointer_kind`), so a
    /// subscript `name [ … ]` subscripts it and its brackets hold the index.
    /// The default knows no such name, which only adds bases and refusals.
    fn declared_pointer(&self, _name: &str) -> bool {
        false
    }
}

/// Family S's read: the may-bind bases it dereferences and the `->` roots
/// whose C02-P-ALIAS obligation it carries, each once, in textual order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ScalarRead {
    pub(crate) bases: Vec<String>,
    pub(crate) arrow_roots: Vec<String>,
}

const TYPE_OPERATORS: &[&str] = &["sizeof", "_Alignof", "alignof", "__alignof__", "__alignof"];

fn push_once(list: &mut Vec<String>, name: &str) {
    if !list.iter().any(|known| known == name) {
        list.push(name.to_owned());
    }
}

/// Whether `texts[index]` (`=`) is an assignment operator rather than part of
/// `==`, `!=`, `<=` or `>=` (`<<=` and `>>=` are assignments).
fn is_assignment(texts: &[&str], index: usize) -> bool {
    let previous = index.checked_sub(1).map(|at| texts[at]);
    texts.get(index + 1) != Some(&"=")
        && (!matches!(previous, Some("=" | "!" | "<" | ">"))
            || (matches!(previous, Some("<" | ">"))
                && index.checked_sub(2).map(|at| texts[at]) == previous))
}

/// Whether `( … )` closing at `close` is a cast: identifiers the reader
/// resolves to a type, then any number of `*`, each optionally followed by
/// admitted pointer qualifiers (card RETURN-FAMILY-RESOLVED-QUALIFIED-CAST).
fn is_cast_group(texts: &[&str], close: usize, names: &impl NameFacts) -> bool {
    let Some(open) = open_of(texts, close) else {
        return false;
    };
    cast_target(&texts[open + 1..close], names).is_some()
}

/// Card **RETURN-FAMILY-RESOLVED-QUALIFIED-CAST**: whether `text` is a
/// pointer qualifier after `*` that `cast_target` admits. Drawn from rule
/// 74u's [`crate::cast_semantics::POINTER_QUALIFIERS`] minus `volatile`,
/// `__volatile`, `__volatile__` and `_Atomic`, which stay fail-closed.
fn is_admitted_pointer_qualifier(text: &str) -> bool {
    crate::cast_semantics::POINTER_QUALIFIERS.contains(&text)
        && !matches!(text, "volatile" | "__volatile" | "__volatile__" | "_Atomic")
}

/// The target of a cast whose parenthesised type is `group`: `Some(true)` for
/// a pointer type, `Some(false)` for another type, `None` when `group` is not
/// a type name the reader resolves.
///
/// Card **RETURN-FAMILY-RESOLVED-QUALIFIED-CAST**: after the resolved
/// specifier-qualifier words, each `*` may be followed by admitted pointer
/// qualifiers ([`is_admitted_pointer_qualifier`]; C11 6.5.4p5 & 6.7.3p5: a
/// cast to a qualified pointer type converts the value as the unqualified
/// pointer type does). `volatile`, `__volatile`, `__volatile__`, `_Atomic`
/// and any non-qualifier word after `*` keep the refusal
/// (`QCore.ReturnFamilyResolvedQualifiedCast`).
fn cast_target(group: &[&str], names: &impl NameFacts) -> Option<bool> {
    let first_star = group.iter().take_while(|text| **text != "*").count();
    let words = &group[..first_star];
    let pointer = &group[first_star..];
    (!words.is_empty()
        && words.iter().all(|text| super::is_identifier(text))
        && names.type_name(words)
        && pointer
            .iter()
            .all(|text| *text == "*" || is_admitted_pointer_qualifier(text)))
    .then_some(!pointer.is_empty())
}

/// Card RETURN-FAMILY-STAR-AFTER-UNRESOLVED-CAST (rule 74h): how a single
/// `&` or `*` reads by the token before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operator {
    /// Nothing, an operator or an opening group precedes it, or a cast the
    /// declaration reader resolves.
    Unary,
    /// An operand ends before it: a name, a number, `]`, or a `)` the shared
    /// detector rules out as a cast.
    Binary,
    /// A `)` neither reader decides: `(T)` with `T` unresolved, `(a)` with
    /// `a` no declared object. Either reading may be C's.
    Undecided,
}

/// Which reading an undecided `)` takes in one count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    /// The group is an operand: the operator is binary.
    Operand,
    /// The group is a cast: the operator is unary.
    Cast,
}

impl Operator {
    fn unary_under(self, reading: Reading) -> bool {
        match self {
            Self::Unary => true,
            Self::Binary => false,
            Self::Undecided => reading == Reading::Cast,
        }
    }

    /// Unary under at least one reading: what every refusal and every base
    /// keys on, so that neither reading's is lost.
    fn may_be_unary(self) -> bool {
        self.unary_under(Reading::Cast)
    }
}

/// How the operator at `index` (`&` or `*`) reads. A `)` is a resolved cast
/// when [`is_cast_group`] resolves its group, an operand when rule 74f's
/// shared detector rules the group out, and undecided otherwise.
fn operator_at(texts: &[&str], index: usize, names: &impl NameFacts) -> Operator {
    let Some(previous) = index.checked_sub(1).map(|at| texts[at]) else {
        return Operator::Unary;
    };
    match previous {
        ")" if is_cast_group(texts, index - 1, names) => Operator::Unary,
        ")" if crate::ampersand_runs::may_close_a_cast(texts, index - 1, names.objects()) => {
            Operator::Undecided
        }
        ")" | "]" => Operator::Binary,
        text if super::is_identifier(text) => Operator::Binary,
        text if text.as_bytes().first().is_some_and(u8::is_ascii_digit) => Operator::Binary,
        _ => Operator::Unary,
    }
}

/// Token indices C may skip: every token after a `?`, `&&` or `||` up to the
/// end of the group that operator is in. A superset of the conditionally
/// evaluated tokens, which only narrows the may-bind admission.
fn conditional_positions(texts: &[&str]) -> Vec<bool> {
    let mut conditional = vec![false; texts.len()];
    let mut depth = 0usize;
    let mut starts: Vec<usize> = Vec::new();
    for (index, text) in texts.iter().enumerate() {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => {
                depth = depth.saturating_sub(1);
                starts.retain(|start| *start <= depth);
            }
            _ => {}
        }
        let connective = *text == "?"
            || (matches!(*text, "&" | "|")
                && (texts.get(index + 1) == Some(text)
                    || index.checked_sub(1).map(|at| texts[at]) == Some(*text)));
        if connective {
            starts.push(depth);
        }
        conditional[index] = starts.iter().any(|start| *start <= depth);
    }
    conditional
}

/// Whether `(` `)` and `[` `]` are properly nested and balanced across `texts`.
fn brackets_balanced(texts: &[&str]) -> bool {
    let mut stack = Vec::new();
    for text in texts {
        match *text {
            "(" => stack.push(")"),
            "[" => stack.push("]"),
            ")" | "]" if stack.pop() != Some(*text) => return false,
            _ => {}
        }
    }
    stack.is_empty()
}

/// Card **RETURN-FAMILY-UNTAKEN-ARM-DIRECT-BASES**: token positions that lie
/// strictly inside an unevaluated arm of a conditional whose condition rule
/// 74z's [`constant::constant_condition`] decides (C11 6.5.15p4).
///
/// Whenever the condition is not decided by rule 74z (non-constant,
/// side-effecting, undefined, or ambiguous), or brackets are unbalanced, or
/// the span holds a lower-precedence `,`, `;`, `{`, `}` or assignment `=`, or
/// the conditional is malformed/GNU `?:`, neither arm is marked. Every
/// position marked `true` is never evaluated by C, so Family S's direct
/// tests, 74r/74t/74w/74y walks, and may-bind refusal skip it
/// (`QCore.ReturnFamilyUntakenArmDirectBases`).
fn untaken_conditional_positions(texts: &[&str]) -> Vec<bool> {
    let mut untaken = vec![false; texts.len()];
    if !brackets_balanced(texts) {
        return untaken;
    }
    mark_untaken_in_span(texts, 0, texts.len(), &mut untaken);
    untaken
}

fn mark_untaken_in_span(texts: &[&str], lo: usize, hi: usize, untaken: &mut [bool]) {
    if lo >= hi {
        return;
    }
    if top_level(texts, lo, hi, |at| {
        matches!(texts[at], "," | ";" | "{" | "}") || (texts[at] == "=" && is_assignment(texts, at))
    })
    .is_some()
    {
        return;
    }
    if let Some(question) = top_level(texts, lo, hi, |at| texts[at] == "?") {
        if question == lo || texts.get(question + 1) == Some(&":") {
            return;
        }
        let Some(colon) = matching_colon(texts, question + 1, hi) else {
            return;
        };
        if colon <= question + 1 || colon + 1 >= hi {
            return;
        }
        match constant::constant_condition(&texts[lo..question]) {
            Some(true) => {
                for slot in &mut untaken[colon + 1..hi] {
                    *slot = true;
                }
                mark_untaken_in_span(texts, question + 1, colon, untaken);
            }
            Some(false) => {
                for slot in &mut untaken[question + 1..colon] {
                    *slot = true;
                }
                mark_untaken_in_span(texts, colon + 1, hi, untaken);
            }
            None => {
                mark_untaken_in_span(texts, lo, question, untaken);
                mark_untaken_in_span(texts, question + 1, colon, untaken);
                mark_untaken_in_span(texts, colon + 1, hi, untaken);
            }
        }
        return;
    }
    let mut at = lo;
    while at < hi {
        if matches!(texts[at], "(" | "[") {
            let Some(close) = close_of(texts, at) else {
                return;
            };
            if close >= hi {
                return;
            }
            mark_untaken_in_span(texts, at + 1, close, untaken);
            at = close + 1;
        } else {
            at += 1;
        }
    }
}

/// Is `texts[index]` followed by a member selection `- >` or `.`?
fn arrow_at(texts: &[&str], index: usize) -> bool {
    texts.get(index) == Some(&"-") && texts.get(index + 1) == Some(&">")
}

/// Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE: is the starred name at
/// `index` the `p` of `(*p).f`? That is `p->f` (C11 6.5.2.3p4) and carries its
/// C02-P-ALIAS obligation. Asked only of a dereferenced name; a cast between
/// the `*` and the name answers yes too, which only adds the obligation.
fn pointee_member(texts: &[&str], index: usize) -> bool {
    let closing = texts[index + 1..]
        .iter()
        .take_while(|text| **text == ")")
        .count();
    let after = index + 1 + closing;
    closing > 0
        && texts.get(after) == Some(&".")
        && texts
            .get(after + 1)
            .is_some_and(|text| super::is_identifier(text))
}

/// After a may-bind root's one dereference ends at `after`, may only `.`
/// selections and closing parentheses follow, and then nothing that
/// continues the access? Card W45-SR5-SOUNDNESS
/// (`SCALAR-READ-PARENTHESISED-DOUBLE-DEREF`): a closing parenthesis no
/// longer ends the reading, so `(q->next)->len` and `(*q)[0]` are the second
/// dereferences they are.
fn ends_one_dereference(texts: &[&str], mut after: usize) -> bool {
    loop {
        if texts.get(after) == Some(&")") {
            after += 1;
        } else if texts.get(after) == Some(&".")
            && texts
                .get(after + 1)
                .is_some_and(|text| super::is_identifier(text))
        {
            after += 2;
        } else {
            break;
        }
    }
    !arrow_at(texts, after) && !matches!(texts.get(after), Some(&"[") | Some(&"(") | Some(&"."))
}

/// Card W45-SR5-SOUNDNESS: how many unary `*` apply to the name at `index`,
/// read back through opening parentheses (`*q`, `(*q)`, `**q`, `*(q->f)`).
/// A `*` behind more opening parentheses than `closing` does not apply to the
/// name alone (`*(T *)p` applies to the cast, never to the type name `T`);
/// `usize::MAX` counts every one, which only refuses. Rule 74h: a `*` after
/// an undecided `)` counts under `reading`'s choice. The count is monotone in
/// that choice, so the operand and cast readings bound every mixed one.
/// Rule 74m: with `through`, a cast group does not stop the count at any
/// `closing` (`*(T *)*q` counts two), so the count with `through` is never
/// less than the count without it.
fn stars_before(
    texts: &[&str],
    index: usize,
    names: &impl NameFacts,
    closing: usize,
    reading: Reading,
    through: bool,
) -> usize {
    let mut at = index;
    let mut stars = 0;
    let mut opened = 0usize;
    while let Some(previous) = at.checked_sub(1) {
        match texts[previous] {
            "(" => {
                opened += 1;
                at = previous;
            }
            "*" if operator_at(texts, previous, names).unary_under(reading) => {
                if opened > closing {
                    break;
                }
                stars += 1;
                at = previous;
            }
            // Card CAST-FORMALIZATION (rule 12h,
            // `W45-SR5-SCALAR-READ-STAR-THROUGH-CAST`): where every `*` counts
            // (before a member or subscript root), a cast group is
            // transparent to the count (`QCore.CastSemantics.cast_transparent`):
            // `*(T *)q->f` dereferences the value `q->f` reads. Card
            // RETURN-FAMILY-DEREF-THROUGH-RESOLVED-CAST (rule 74m): so is a
            // starred root's when `through` asks, so that `*(T *)*q`, which
            // dereferences the value `*q` reads, counts two.
            ")" if (closing == usize::MAX || through)
                && let Some(open) = crate::cast_semantics::type_group_open(texts, previous) =>
            {
                at = open;
            }
            _ => break,
        }
    }
    stars
}

/// Card RETURN-FAMILY-STAR-OUTSIDE-ROOT-PARENTHESES (rule 74s): is a
/// parenthesised group enclosing the name at `index` itself dereferenced?
/// `stars_before` stops at a binary operator and at a `*` beyond the root's
/// own parentheses, so `*(*q + 1)`, `*(1 + *q)` and `(*q + 1)[0]` counted one
/// `*`. The reader cannot tell whether such a group's value is the pointer
/// computed from the root, so every enclosing group refuses that is
/// dereferenced, a group outside a subscript included: [`group_dereferenced`].
/// An unbalanced group refuses too. Only refuses.
fn outside_dereference(texts: &[&str], index: usize, names: &impl NameFacts) -> bool {
    let mut depth = 0usize;
    for (close, text) in texts.iter().enumerate().skip(index + 1) {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" if depth > 0 => depth -= 1,
            ")" => match open_of(texts, close) {
                Some(open) if !group_dereferenced(texts, open, close, names) => {}
                _ => return true,
            },
            _ => {}
        }
    }
    false
}

/// Rule 74s: the group `texts[open..=close]` is dereferenced when a `[` or
/// `->` follows its `)`, or when the token before its `(`, read back through
/// any parenthesised group (a cast, an undecided group, or a call group the
/// expression refuses anyway), is a `*` that may be unary under either of
/// rule 74h's readings. A binary `*` (`n * (*q + 1)`) is not one.
fn group_dereferenced(texts: &[&str], open: usize, close: usize, names: &impl NameFacts) -> bool {
    if arrow_at(texts, close + 1) || texts.get(close + 1) == Some(&"[") {
        return true;
    }
    let mut at = open;
    while let Some(previous) = at.checked_sub(1) {
        match texts[previous] {
            ")" => match open_of(texts, previous) {
                Some(group) => at = group,
                None => return true,
            },
            "*" => return operator_at(texts, previous, names).may_be_unary(),
            _ => return false,
        }
    }
    false
}

/// Rule 74r: whether the name at `index` is a word of a cast's type name: it
/// stands in a parenthesised group of names and `*`s with only names before
/// it, and the group is no value group, that is, it holds more than one
/// token (`( long * )`, `( unsigned long )`, `( long * const )`) or its one
/// name is followed by what may start an operand (`( T ) x`, `( T ) * x`).
/// `( p )` before the end, a `)` or a binary-only operator is a value group,
/// and its name may be a root (`* ( long * ) ( p )`). A name this calls a
/// type word only keeps the base's reading.
fn cast_type_word(texts: &[&str], index: usize, names: &impl NameFacts) -> bool {
    // Card CAST-TYPE-WORD-NESTED-DECLARATOR: a specifier word or pointer
    // qualifier of a nested abstract declarator group that
    // `cast_semantics::type_group_open` reads as a type is no root (sharing
    // `cast_semantics`' reader, never a second detector).
    if crate::cast_semantics::nested_type_word(texts, index) {
        return true;
    }
    let mut first = index;
    while first
        .checked_sub(1)
        .is_some_and(|previous| super::is_identifier(texts[previous]))
    {
        first -= 1;
    }
    let Some(open) = first.checked_sub(1).filter(|open| texts[*open] == "(") else {
        return false;
    };
    let mut close = index + 1;
    while texts
        .get(close)
        .is_some_and(|text| *text == "*" || super::is_identifier(text))
    {
        close += 1;
    }
    crate::composable_syntax::classify_paren_group(texts, open, close, |w| names.type_name(&[w]))
        == crate::composable_syntax::ParenGroupKind::CastType
}

/// Card RETURN-FAMILY-UNTRACKED-DEREF-THROUGH-CAST (rule 74r): whether a `*`
/// that may be unary under either of rule 74h's readings dereferences the
/// untracked root at `index` through opening parentheses and through groups
/// `cast_semantics::type_group_open` reads as a type (rule 12h's
/// transparency), so that `*(T *)p`, `*(T *)(U *)p` and `*((T *)p)` make `p`
/// a base as `*p` does. It only adds bases, each an obligation the flow check
/// must discharge (`QCore.ReturnFamilyUntrackedDerefCast`). A word of a
/// cast's type name ([`cast_type_word`]) is no root, so `long` in
/// `* ( long * ) p` is not made a base.
fn dereferenced_through_groups(texts: &[&str], index: usize, names: &impl NameFacts) -> bool {
    if cast_type_word(texts, index, names) {
        return false;
    }
    let mut at = index;
    while let Some(previous) = at.checked_sub(1) {
        match texts[previous] {
            "(" => at = previous,
            ")" => match crate::cast_semantics::type_group_open(texts, previous) {
                Some(open) => at = open,
                None => return false,
            },
            "*" => return operator_at(texts, previous, names).may_be_unary(),
            _ => return false,
        }
    }
    false
}

/// Card RETURN-FAMILY-UNTRACKED-MEMBER-THROUGH-CAST (rule 74t): the access
/// (`->` or `[`) that reaches the untracked root at `index` through closing
/// parentheses whose groups hold nothing before the root but opening
/// parentheses and groups `cast_semantics::type_group_open` reads as a type
/// (rule 12h's transparency), so that `((T *)p)->f`, `((T *)p)[i]`,
/// `((T *)(p))->f` and `(p)->f` make `p` a base as `p->f` and `p[i]` do.
/// `Some(true)` is a `->`, `Some(false)` a `[`, and `None` is no such access:
/// at least one `)` must stand between the root and the access (the direct
/// spellings are the old test's), and no more than the walk back opened, so
/// a group with an operand before the root (`( n + p )`, `( n + ( p ) )`) is
/// never read through. (`f ( p ) -> m` reads as an access of `p`: one more
/// base in an expression family S refuses as a call anyway.) A cast's type
/// word is followed inside its group by
/// another word, a `*` or the `)` before an operand, never by `)` then `->`
/// or `[`, so it is no root here. It only adds bases and `->` roots
/// (`QCore.ReturnFamilyUntrackedMemberCast`).
fn accessed_through_groups(texts: &[&str], index: usize) -> Option<bool> {
    let mut at = index;
    let mut opened = 0usize;
    while let Some(previous) = at.checked_sub(1) {
        match texts[previous] {
            "(" => {
                opened += 1;
                at = previous;
            }
            ")" => match crate::cast_semantics::type_group_open(texts, previous) {
                Some(open) => at = open,
                None => break,
            },
            _ => break,
        }
    }
    let closes = texts[index + 1..]
        .iter()
        .take(opened)
        .take_while(|text| **text == ")")
        .count();
    let after = index + 1 + closes;
    if closes == 0 {
        None
    } else if arrow_at(texts, after) {
        Some(true)
    } else if texts.get(after) == Some(&"[") {
        Some(false)
    } else {
        None
    }
}

/// Rule 74w: what [`accessed_through_arithmetic`] read past an untracked
/// root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArithmeticAccess {
    /// No additive group crossed, or nothing accesses what the walk reached:
    /// the other tests' reading stands.
    None,
    /// `( p + n ) - > f`: a base and a `->` root.
    Arrow,
    /// `( p + n ) [ i ]` or `* ( n + p )`: a base.
    Element,
    /// An access through an additive group whose other operands the reader
    /// cannot classify (`( p - q ) - > f`): family S refuses.
    Unclassified,
    /// Rule 82: `Unclassified` only because a crossed group is a conditional
    /// whose arm holds the span, every crossed group classified when the
    /// arm's `?` or `:` delimit it (`( c ? 1 + p - n : a ) - > f`): family S
    /// refuses unless rule 74x made the root a base, and a `->` root when
    /// `true` (`->` accesses what the walk reached).
    Arm(bool),
}

/// Rule 74w: whether `part`, the other operands of an additive group around
/// the root, holds only what can never be a pointer: numeric literals,
/// declared scalars (no pointer level, [`NameFacts::declared_scalar`]), a
/// type operator over a resolved type name, parentheses and `+ - * / %`.
fn integer_operands(part: &[&str], names: &impl NameFacts) -> bool {
    let mut at = 0usize;
    while at < part.len() {
        let text = part[at];
        if TYPE_OPERATORS.contains(&text) {
            let Some(close) = part
                .get(at + 1)
                .filter(|next| **next == "(")
                .and_then(|_| close_of(part, at + 1))
            else {
                return false;
            };
            let words = &part[at + 2..close];
            if words.is_empty()
                || !words.iter().all(|word| super::is_identifier(word))
                || !names.type_name(words)
            {
                return false;
            }
            at = close + 1;
            continue;
        }
        let integer = matches!(text, "(" | ")" | "+" | "-" | "*" | "/" | "%")
            || text.as_bytes().first().is_some_and(u8::is_ascii_digit)
            || (super::is_identifier(text) && names.declared_scalar(text));
        if !integer {
            return false;
        }
        at += 1;
    }
    true
}

/// Rule 74w: whether `text` may end an operand, so that an operator after it
/// is binary.
fn operand_end(text: &str) -> bool {
    matches!(text, ")" | "]")
        || super::is_identifier(text)
        || text.as_bytes().first().is_some_and(u8::is_ascii_digit)
}

/// Rule 74w: the `(` of the innermost group around `start..=end`, and its
/// matching `)`, when the innermost bracket around it is a `(`.
fn enclosing_group(texts: &[&str], start: usize) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    for at in (0..start).rev() {
        match texts[at] {
            ")" | "]" => depth += 1,
            "(" if depth == 0 => return close_of(texts, at).map(|close| (at, close)),
            "[" if depth == 0 => return None,
            "(" | "[" => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Rule 82: the arm `a_lo..a_hi` of the conditional group `open..=close`
/// that holds the span `lo..=hi`, a term at the group's top level: the
/// tokens between the nearest top-level `?` or `:` before the span and the
/// nearest after it (or the group's `)`). `None` when the group holds no
/// top-level `?`, nothing delimits the span before it, or a `?` follows it
/// (the span is a condition, never an arm).
fn arm_around(
    texts: &[&str],
    open: usize,
    close: usize,
    lo: usize,
    hi: usize,
) -> Option<(usize, usize)> {
    let delimiter = |at: usize| matches!(texts[at], "?" | ":");
    top_level(texts, open + 1, close, |at| texts[at] == "?")?;
    let mut before = None;
    let mut from = open + 1;
    while let Some(at) = top_level(texts, from, lo, delimiter) {
        before = Some(at);
        from = at + 1;
    }
    let after = top_level(texts, hi + 1, close, delimiter);
    if after.is_some_and(|at| texts[at] == "?") {
        return None;
    }
    Some((before? + 1, after.unwrap_or(close)))
}

/// Card RETURN-FAMILY-UNTRACKED-ACCESS-THROUGH-ARITHMETIC (rule 74w): the
/// access that reaches the untracked, non-scalar root at `index` through
/// pointer arithmetic. The walk keeps a span `lo..=hi` of what it has read,
/// starting at the root, and widens it outward through a group
/// `cast_semantics::type_group_open` reads as a type before it (rule 12h's
/// transparency), through a `(` and `)` right around it, and through a
/// parenthesised **arithmetic group**: a binary `+`, `-`, `/` or `%` (never
/// `- >`, never `*`, which a type group spells too) next to the span, the
/// other neighbour such an operator or the group's own parenthesis, inside
/// the innermost `( … )` around the span, which becomes the span. Only that
/// group's matching `)` is read, so no closing parenthesis past the ones the
/// walk opened is. When at least one such group was crossed, a `->` or `[`
/// after the span, or a `*` before it that may be unary under either of
/// rule 74h's readings, accesses the root: `( p + n ) - > f`,
/// `( n + p ) [ i ]`, `( ( T * ) p - n ) - > f`, `( ( T * ) ( p + n ) ) - > f`,
/// `* ( n + p )`. A group is classified when the span is a term of a sum
/// (`+`, `-` or the group's parenthesis on each side) and
/// [`integer_operands`] accepts the rest; an access through any other
/// crossed group (`( p - q ) - > f`, `( n % p ) - > f`) is
/// [`ArithmeticAccess::Unclassified`] and family S refuses
/// (`QCore.ReturnFamilyUntrackedArithAccess`).
fn accessed_through_arithmetic(
    texts: &[&str],
    index: usize,
    names: &impl NameFacts,
) -> ArithmeticAccess {
    let (mut lo, mut hi) = (index, index);
    let mut crossed = false;
    let mut classified = true;
    // Rule 82: whether a conditional's arm delimited a crossed group, and
    // whether every crossed group is classified with the arm's `?` or `:`
    // standing in for a conditional group's parentheses.
    let mut delimited = false;
    let mut classified_in_arms = true;
    loop {
        if let Some(open) = lo
            .checked_sub(1)
            .filter(|previous| texts[*previous] == ")")
            .and_then(|previous| crate::cast_semantics::type_group_open(texts, previous))
        {
            lo = open;
            continue;
        }
        let left = lo.checked_sub(1).map(|previous| texts[previous]);
        let right = texts.get(hi + 1).copied();
        if left == Some("(") && right == Some(")") {
            lo -= 1;
            hi += 1;
            continue;
        }
        // An arithmetic operator next to the span, binary (after an
        // operand) on the left: a unary operator binds tighter, so its
        // operand, not the span, is the term (`( * p + 1 )`, `( - p )`).
        // A `*` is never read as a product: a type group's `*` reads the
        // same (`( long * const )`), and a product is no pointer.
        let left_binary =
            matches!(left, Some("+" | "-" | "/" | "%")) && lo >= 2 && operand_end(texts[lo - 2]);
        let right_operator =
            matches!(right, Some("+" | "-" | "/" | "%")) && !arrow_at(texts, hi + 1);
        if !((left_binary || left == Some("(")) && (right_operator || right == Some(")"))) {
            break;
        }
        let Some((open, close)) = enclosing_group(texts, lo) else {
            break;
        };
        // Classified: the span is a term of the sum (`+`, `-` or the
        // group's own parenthesis on each side, so no product holds it), and
        // the other operands can never be a pointer.
        let term_of = |from: usize, to: usize| {
            let clean_left = (left_binary && matches!(left, Some("+" | "-"))) || lo == from;
            let clean_right = (right_operator && matches!(right, Some("+" | "-"))) || hi + 1 == to;
            clean_left
                && clean_right
                && integer_operands(&texts[from..lo], names)
                && integer_operands(&texts[hi + 1..to], names)
        };
        if !term_of(open + 1, close) {
            classified = false;
        }
        let arm = arm_around(texts, open, close, lo, hi);
        delimited |= arm.is_some();
        if !arm.map_or_else(|| term_of(open + 1, close), |(from, to)| term_of(from, to)) {
            classified_in_arms = false;
        }
        crossed = true;
        lo = open;
        hi = close;
    }
    if !crossed {
        return ArithmeticAccess::None;
    }
    let arrow = arrow_at(texts, hi + 1);
    let element = texts.get(hi + 1) == Some(&"[")
        || lo.checked_sub(1).is_some_and(|star| {
            texts[star] == "*" && operator_at(texts, star, names).may_be_unary()
        });
    match (arrow || element, classified) {
        (false, _) => ArithmeticAccess::None,
        (true, false) if delimited && classified_in_arms => ArithmeticAccess::Arm(arrow),
        (true, false) => ArithmeticAccess::Unclassified,
        (true, true) if arrow => ArithmeticAccess::Arrow,
        (true, true) => ArithmeticAccess::Element,
    }
}

/// Rule 74x: the untracked roots of accessed conditional arms, by token
/// index: every one a base, and the `->` ones also `->` roots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ConditionalRoots {
    bases: BTreeSet<usize>,
    arrows: BTreeSet<usize>,
}

/// Rule 74x: the first index in `lo..hi` where `wanted` holds at bracket
/// depth zero.
fn top_level(
    texts: &[&str],
    lo: usize,
    hi: usize,
    mut wanted: impl FnMut(usize) -> bool,
) -> Option<usize> {
    let mut depth = 0usize;
    for (at, text) in texts.iter().enumerate().take(hi).skip(lo) {
        match *text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.saturating_sub(1),
            _ if depth == 0 && wanted(at) => return Some(at),
            _ => {}
        }
    }
    None
}

/// Rule 74x: the `:` in `lo..hi` that closes the conditional whose `?` is
/// just before `lo`, counting the nested conditionals of its middle arm.
fn matching_colon(texts: &[&str], lo: usize, hi: usize) -> Option<usize> {
    let mut open = 0usize;
    top_level(texts, lo, hi, |at| match texts[at] {
        "?" => {
            open += 1;
            false
        }
        ":" if open == 0 => true,
        ":" => {
            open -= 1;
            false
        }
        _ => false,
    })
}

/// Rule 74x: whether `lo..hi` is a value C loads from memory: a unary `*`
/// of an operand, or a name or parenthesised group followed by at least one
/// `- > F`, `. F` or `[ … ]` that ends at `hi`. Its roots are read by the
/// old tests (a member, subscript or starred root is a base already), and
/// what it loads is a place of an untracked object the function never
/// names, so it yields no root here.
fn loaded_value(texts: &[&str], lo: usize, hi: usize) -> bool {
    if texts[lo] == "*" {
        return hi > lo + 1;
    }
    let mut at = if texts[lo] == "(" {
        match close_of(texts, lo) {
            Some(close) if close < hi => close + 1,
            _ => return false,
        }
    } else if super::is_identifier(texts[lo]) {
        lo + 1
    } else {
        return false;
    };
    let mut postfix = false;
    while at < hi {
        if arrow_at(texts, at) || texts[at] == "." {
            let member = at + if texts[at] == "." { 1 } else { 2 };
            if member >= hi || !super::is_identifier(texts[member]) {
                return false;
            }
            at = member + 1;
        } else if texts[at] == "[" {
            match close_of(texts, at) {
                Some(close) if close < hi => at = close + 1,
                _ => return false,
            }
        } else {
            return false;
        }
        postfix = true;
    }
    postfix
}

/// Rule 74x: the untracked, non-scalar roots of the value `lo..hi` (an arm
/// of an accessed conditional) yields, pushed onto `roots`; `false` when the
/// reader cannot classify the arm, which refuses the expression. An arm is
/// classified when it is, after its parentheses: a conditional, whose
/// condition is a read and both of whose arms are classified (rule 74z's
/// [`conditional_arm_roots`] keeps only the evaluated arm's roots under a
/// decided condition); a sum whose binary `+` and
/// `-` terms are all [`integer_operands`] but at most one, itself
/// classified and not subtracted; a cast of a classified operand; a numeric
/// literal or a declared scalar (no root); a name this body never binds (a
/// root); or a [`loaded_value`]. A string, a unary `-`, `!` or `~`, a
/// product or comparison of the whole arm, a may-bind name and every other
/// spelling refuse.
fn arm_roots(
    texts: &[&str],
    lo: usize,
    hi: usize,
    names: &impl NameFacts,
    roots: &mut Vec<usize>,
) -> bool {
    if lo >= hi {
        return false;
    }
    if texts[lo] == "(" && close_of(texts, lo) == Some(hi - 1) {
        return arm_roots(texts, lo + 1, hi - 1, names, roots);
    }
    if let Some(question) = top_level(texts, lo, hi, |at| texts[at] == "?") {
        let Some(colon) = matching_colon(texts, question + 1, hi) else {
            return false;
        };
        return question > lo
            && conditional_arm_roots(texts, (lo, question, colon, hi), names, roots);
    }
    let binary = |at: usize| {
        matches!(texts[at], "+" | "-")
            && at > lo
            && operand_end(texts[at - 1])
            && !arrow_at(texts, at)
    };
    if top_level(texts, lo, hi, binary).is_some() {
        let mut pointer: Option<(usize, usize)> = None;
        let mut start = lo;
        while start < hi {
            let end = top_level(texts, start + 1, hi, binary).unwrap_or(hi);
            let term = if start == lo { start } else { start + 1 };
            if term >= end {
                return false;
            }
            if !integer_operands(&texts[term..end], names) {
                if pointer.is_some() || (texts[start] == "-" && start != lo) {
                    return false;
                }
                pointer = Some((term, end));
            }
            start = end;
        }
        return pointer.is_none_or(|(term, end)| arm_roots(texts, term, end, names, roots));
    }
    if loaded_value(texts, lo, hi) {
        return true;
    }
    if texts[lo] == "("
        && let Some(close) = close_of(texts, lo)
        && close + 1 < hi
        && crate::cast_semantics::type_group_open(texts, close) == Some(lo)
    {
        // Card CAST-TYPE-WORD-NESTED-DECLARATOR: `type_group_open` reads both
        // flat (rule 74u) and nested abstract declarator (rule 74ua) cast
        // groups; reading through a nested cast arm preserves all operand
        // roots while refusing non-type groups and unclassifiable operands
        // (`QCore.CastTypeWordNestedDeclarator.armCastNested_preserves_operand_roots`).
        return arm_roots(texts, close + 1, hi, names, roots);
    }
    if hi == lo + 1 {
        let text = texts[lo];
        if text.as_bytes().first().is_some_and(u8::is_ascii_digit)
            || (super::is_identifier(text) && names.declared_scalar(text))
        {
            return true;
        }
        if super::is_identifier(text) && names.untracked(text) {
            roots.push(lo);
            return true;
        }
    }
    false
}

/// Card RETURN-FAMILY-CONDITIONAL-CONSTANT-PRUNING (rule 74z): the roots of
/// the conditional `lo..hi` whose `?` is at `question` and whose `:` is at
/// `colon`. Both arms are classified, so an arm the reader cannot classify
/// refuses as under rule 74x. When the condition `lo..question` is an
/// integer constant expression the reader evaluates exactly
/// ([`constant::constant_condition`]), only the roots of the arm C evaluates
/// (C11 6.5.15p4) are pushed: `( 0 ? p : q ) - > n` yields `q`,
/// `( 1 ? q : p ) - > n` yields `q`. An undecided condition pushes both, rule
/// 74x's reading (`QCore.ReturnFamilyConditionalConstant`).
fn conditional_arm_roots(
    texts: &[&str],
    (lo, question, colon, hi): (usize, usize, usize, usize),
    names: &impl NameFacts,
    roots: &mut Vec<usize>,
) -> bool {
    let (mut middle, mut last) = (Vec::new(), Vec::new());
    if !(arm_roots(texts, question + 1, colon, names, &mut middle)
        && arm_roots(texts, colon + 1, hi, names, &mut last))
    {
        return false;
    }
    match constant::constant_condition(&texts[lo..question]) {
        Some(true) => roots.extend(middle),
        Some(false) => roots.extend(last),
        None => roots.extend(middle.into_iter().chain(last)),
    }
    true
}

/// Rule 74x: what accesses the conditional group `lo..=hi`, widened outward
/// as rule 74w's walk widens a root: through a group
/// `cast_semantics::type_group_open` reads as a type before it, a `(` and
/// `)` right around it, and a parenthesised arithmetic group around it,
/// which is classified as in [`accessed_through_arithmetic`]. Unlike that
/// walk no arithmetic group needs to be crossed: the conditional group is
/// already a value of its own. Card
/// RETURN-FAMILY-CONDITIONAL-GROUP-WALK-NESTED: a crossed outer conditional
/// group whose arm holds the span is also classified within that arm via
/// [`arm_around`], returning [`ArithmeticAccess::Arm`] when that is the only
/// unclassified reading.
fn conditional_group_access(
    texts: &[&str],
    mut lo: usize,
    mut hi: usize,
    names: &impl NameFacts,
) -> ArithmeticAccess {
    let mut classified = true;
    // Card RETURN-FAMILY-CONDITIONAL-GROUP-WALK-NESTED: mirror rule 82's arm
    // classification when widening a nested conditional group through an
    // outer conditional's arm sum.
    let mut delimited = false;
    let mut classified_in_arms = true;
    loop {
        if let Some(open) = lo
            .checked_sub(1)
            .filter(|previous| texts[*previous] == ")")
            .and_then(|previous| crate::cast_semantics::type_group_open(texts, previous))
        {
            lo = open;
            continue;
        }
        let left = lo.checked_sub(1).map(|previous| texts[previous]);
        let right = texts.get(hi + 1).copied();
        if left == Some("(") && right == Some(")") {
            lo -= 1;
            hi += 1;
            continue;
        }
        let left_binary =
            matches!(left, Some("+" | "-" | "/" | "%")) && lo >= 2 && operand_end(texts[lo - 2]);
        let right_operator =
            matches!(right, Some("+" | "-" | "/" | "%")) && !arrow_at(texts, hi + 1);
        if !((left_binary || left == Some("(")) && (right_operator || right == Some(")"))) {
            break;
        }
        let Some((open, close)) = enclosing_group(texts, lo) else {
            break;
        };
        let term_of = |from: usize, to: usize| {
            let clean_left = (left_binary && matches!(left, Some("+" | "-"))) || lo == from;
            let clean_right = (right_operator && matches!(right, Some("+" | "-"))) || hi + 1 == to;
            clean_left
                && clean_right
                && integer_operands(&texts[from..lo], names)
                && integer_operands(&texts[hi + 1..to], names)
        };
        if !term_of(open + 1, close) {
            classified = false;
        }
        let arm = arm_around(texts, open, close, lo, hi);
        delimited |= arm.is_some();
        if !arm.map_or_else(|| term_of(open + 1, close), |(from, to)| term_of(from, to)) {
            classified_in_arms = false;
        }
        lo = open;
        hi = close;
    }
    let arrow = arrow_at(texts, hi + 1);
    let element = texts.get(hi + 1) == Some(&"[")
        || lo.checked_sub(1).is_some_and(|star| {
            texts[star] == "*" && operator_at(texts, star, names).may_be_unary()
        });
    match (arrow || element, classified) {
        (false, _) => ArithmeticAccess::None,
        (true, false) if delimited && classified_in_arms => ArithmeticAccess::Arm(arrow),
        (true, false) => ArithmeticAccess::Unclassified,
        (true, true) if arrow => ArithmeticAccess::Arrow,
        (true, true) => ArithmeticAccess::Element,
    }
}

/// Card RETURN-FAMILY-UNTRACKED-CONDITIONAL-ACCESS (rule 74x): the roots of
/// every parenthesised conditional group that `->`, `[` or a `*` that may be
/// unary accesses ([`conditional_group_access`]), from both arms
/// ([`arm_roots`]): `( c ? p : q ) - > f`, `( c ? p : q ) [ i ]`,
/// `* ( c ? p : q )`, `( ( T * ) ( c ? p : q ) ) - > f`,
/// `( ( c ? p : q ) + n ) - > f`, `( c ? ( d ? p : r ) : q ) - > f`,
/// `( c ? p + n : q ) - > f`. The condition is a read and is never decided.
/// `None` refuses the expression: an accessed group with an arm the reader
/// cannot classify, or reached through an unclassified arithmetic group.
/// A conditional group nothing accesses (`( c ? p : q ) != 0`,
/// `( c ? p - > n : q - > n )`) yields nothing
/// (`QCore.ReturnFamilyUntrackedConditionalAccess`).
fn conditional_roots(texts: &[&str], names: &impl NameFacts) -> Option<ConditionalRoots> {
    let mut found = ConditionalRoots::default();
    let mut accepted: Vec<(usize, usize)> = Vec::new();
    for open in 0..texts.len() {
        if texts[open] != "(" {
            continue;
        }
        let Some(close) = close_of(texts, open) else {
            continue;
        };
        if top_level(texts, open + 1, close, |at| texts[at] == "?").is_none() {
            continue;
        }
        let access = conditional_group_access(texts, open, close, names);
        let arrow = match access {
            ArithmeticAccess::None => continue,
            ArithmeticAccess::Unclassified => return None,
            // Card RETURN-FAMILY-CONDITIONAL-GROUP-WALK-NESTED: a nested
            // conditional group whose widening crossed an outer conditional's
            // arm sum is already read when rule 74x accepted an enclosing
            // outer conditional group; otherwise keep the refusal.
            ArithmeticAccess::Arm(_) => {
                if accepted
                    .iter()
                    .any(|&(outer_open, outer_close)| outer_open < open && close < outer_close)
                {
                    continue;
                }
                return None;
            }
            ArithmeticAccess::Arrow => true,
            ArithmeticAccess::Element => false,
        };
        let mut roots = Vec::new();
        if !arm_roots(texts, open + 1, close, names, &mut roots) {
            return None;
        }
        accepted.push((open, close));
        for root in roots {
            found.bases.insert(root);
            if arrow {
                found.arrows.insert(root);
            }
        }
    }
    Some(found)
}

/// Card **RECORD-VALUE-NULL-MEMBER-DEREF**: whether a member selection ending
/// at `member` (`X . member` or `X -> member`) is itself dereferenced by a
/// subsequent `->`, directly (`r.q->n`, `p->q->n`) or through closing
/// parentheses (`(r.q)->n`, `(p->q)->n`), outside an untaken conditional arm.
/// Family S tracks no nullness obligation for a pointer member, so any such
/// dereference refuses fail-closed (`None`).
fn member_dereferenced_by_arrow(texts: &[&str], member: usize, untaken: &[bool]) -> bool {
    if untaken.get(member).copied().unwrap_or(false) {
        return false;
    }
    let mut after = member + 1;
    while texts.get(after) == Some(&")") {
        after += 1;
    }
    arrow_at(texts, after)
}

/// Family S's shape and name premises over one `return` expression. `None`
/// keeps the refusal. The declared-result premise and the descriptor premise
/// are the caller's.
pub(crate) fn scalar_read(texts: &[&str], names: &impl NameFacts) -> Option<ScalarRead> {
    if texts.is_empty() {
        return None;
    }
    let conditional = conditional_positions(texts);
    let untaken = untaken_conditional_positions(texts);
    // Rule 74x: the roots of accessed conditional arms; an arm the reader
    // cannot classify refuses.
    let conditional_arms = conditional_roots(texts, names)?;
    let mut read = ScalarRead::default();
    let mut index = 0usize;
    while index < texts.len() {
        let text = texts[index];
        let next = texts.get(index + 1).copied();
        match text {
            "{" | "}" | "," | ";" => return None,
            "=" if is_assignment(texts, index) => return None,
            "+" | "-" if next == Some(text) => return None,
            "?" if next == Some(":") => return None,
            "&" if next == Some("&") => {
                index += 2;
                continue;
            }
            // Rule 74h: refused when either reading takes an address.
            "&" if operator_at(texts, index, names).may_be_unary() => return None,
            "." | "-" if text == "." || next == Some(">") => {
                // A member name is not a value name; a member called is a
                // call. Card RECORD-VALUE-NULL-MEMBER-DEREF: a member pointer
                // dereferenced by a subsequent `->` (`r.q->n`, `p->q->n`,
                // `(r.q)->n`) carries no nullness obligation in family S and
                // refuses fail-closed.
                let member = index + if text == "." { 1 } else { 2 };
                if !texts
                    .get(member)
                    .is_some_and(|text| super::is_identifier(text))
                    || texts.get(member + 1) == Some(&"(")
                    || member_dereferenced_by_arrow(texts, member, &untaken)
                {
                    return None;
                }
                index = member + 1;
                continue;
            }
            // A call through a parenthesised or subscripted operand; a cast
            // group followed by a parenthesised operand is not a call.
            ")" if next == Some("(") && !is_cast_group(texts, index, names) => return None,
            "]" if next == Some("(") => return None,
            _ => {}
        }
        if TYPE_OPERATORS.contains(&text) {
            // Only over a parenthesised, resolved, never variably modified
            // type name: an operand C does not evaluate.
            if next != Some("(") {
                return None;
            }
            let close = close_of(texts, index + 1)?;
            let words = &texts[index + 2..close];
            if words.is_empty()
                || !words.iter().all(|text| super::is_identifier(text))
                || !names.type_name(words)
            {
                return None;
            }
            index = close + 1;
            continue;
        }
        if !super::is_identifier(text) {
            index += 1;
            continue;
        }
        if next == Some("(") {
            // A call of any kind.
            return None;
        }
        // Card CAST-TYPE-WORD-NESTED-DECLARATOR: a specifier word or pointer
        // qualifier inside a nested abstract declarator group that
        // `cast_semantics::type_group_open` reads as a type is no root (not a
        // dereferenced base and not a may-bind variable). Expression tokens
        // inside `[ … ]`, `typeof ( … )`, `__attribute__ ( ( … ) )` and
        // parameter suffixes are never skipped.
        if crate::cast_semantics::nested_type_word(texts, index) {
            index += 1;
            continue;
        }
        // Card RETURN-FAMILY-UNTAKEN-ARM-DIRECT-BASES: a token strictly
        // inside an unevaluated arm of a conditional whose condition rule 74z
        // decides is never evaluated by C (C11 6.5.15p4). Skip direct tests,
        // 74r/74t/74w/74y walks, and may-bind refusal for this position.
        if untaken[index] {
            index += 1;
            continue;
        }
        if names.declared_scalar(text) && !names.untracked(text) {
            // A scalar binds no identity; it is not dereferenced.
            index += 1;
            continue;
        }
        if names.untracked(text) {
            // Anything goes; a directly dereferenced root is still a base, so
            // the flow check stands behind the syntactic premise.
            if arrow_at(texts, index + 1) {
                push_once(&mut read.arrow_roots, text);
            }
            // Rule 74h: a base when either reading dereferences it, the
            // union of both readings' bases. Rule 74r: also when a `*`
            // dereferences it through parentheses and cast groups.
            let starred = (index >= 1
                && texts[index - 1] == "*"
                && operator_at(texts, index - 1, names).may_be_unary())
                || dereferenced_through_groups(texts, index, names);
            if starred && pointee_member(texts, index) {
                push_once(&mut read.arrow_roots, text);
            }
            // Rule 74t: a member or subscript root also through closing
            // parentheses and cast groups, with its `->` reading.
            let accessed = accessed_through_groups(texts, index);
            if accessed == Some(true) {
                push_once(&mut read.arrow_roots, text);
            }
            // Rule 74w: an access through pointer arithmetic on the root; a
            // declared scalar is an index, never the pointer. An access
            // through a sum the reader cannot classify refuses.
            let arithmetic = if names.declared_scalar(text) {
                ArithmeticAccess::None
            } else {
                accessed_through_arithmetic(texts, index, names)
            };
            match arithmetic {
                ArithmeticAccess::Unclassified => return None,
                // Rule 82: the arm's refusal stands unless rule 74x read the
                // arm and made this root a base.
                ArithmeticAccess::Arm(_) if !conditional_arms.bases.contains(&index) => {
                    return None;
                }
                ArithmeticAccess::Arrow | ArithmeticAccess::Arm(true) => {
                    push_once(&mut read.arrow_roots, text)
                }
                ArithmeticAccess::None
                | ArithmeticAccess::Element
                | ArithmeticAccess::Arm(false) => {}
            }
            // Rule 74x: an arm of an accessed conditional, either arm.
            if conditional_arms.arrows.contains(&index) {
                push_once(&mut read.arrow_roots, text);
            }
            if arrow_at(texts, index + 1)
                || next == Some("[")
                || starred
                || accessed.is_some()
                || arithmetic != ArithmeticAccess::None
                || conditional_arms.bases.contains(&index)
            {
                push_once(&mut read.bases, text);
            }
            // Rule 74y: a root filling a subscript's brackets is the pointer
            // (C11 6.5.2.1p2, `n [ p ]` is `* ( n + p )`) unless the
            // subscripted operand is a declared pointer; a declared scalar is
            // an index, never the pointer.
            match if names.declared_scalar(text) {
                SubscriptIndex::None
            } else {
                subscript_index(texts, index, names)
            } {
                SubscriptIndex::Unclassified => return None,
                SubscriptIndex::Base => push_once(&mut read.bases, text),
                SubscriptIndex::None => {}
            }
            index += 1;
            continue;
        }
        // Card W45-RETURN-BOUND-BASE-POSITIONS (Part A): a record-object
        // member read (`state.err`, `state.sub.err`) using `.` performs no
        // pointer dereference. Admit it without requiring a pointer base check
        // (even after `?`, `&&`, or `||`, since no dereference occurs), while
        // keeping every pointer dereference (`*state.p`, `state.p->f`,
        // `*(state.p + 1)`, `(state.p)->f`, `n[state.p]`) fail-closed.
        if next == Some(".")
            && stars_before(texts, index, names, usize::MAX, Reading::Cast, true) == 0
            && texts
                .get(index + 2)
                .is_some_and(|member| super::is_identifier(member))
            && ends_one_dereference(texts, index + 3)
            && !outside_dereference(texts, index, names)
            && !inside_undecided_subscript(texts, index, names)
        {
            index += 1;
            continue;
        }
        // A name this body may bind: the root of exactly one dereference C
        // always evaluates, and nothing else.
        if conditional[index] {
            return None;
        }
        // Card W45-SR5-SOUNDNESS: a `*` counts through parentheses, and the
        // one dereference must end after them too. Before a member or
        // subscript root every `*` counts (it only refuses); a starred root
        // counts the `*`s whose parentheses close right after the name.
        // Rule 74h: a member or subscript root counts an undecided `*` (the
        // cast reading, the larger count); a starred root needs exactly one
        // under both readings, so neither reading's refusal is lost.
        let root = if arrow_at(texts, index + 1) {
            stars_before(texts, index, names, usize::MAX, Reading::Cast, true) == 0
                && texts
                    .get(index + 3)
                    .is_some_and(|text| super::is_identifier(text))
                && ends_one_dereference(texts, index + 4)
        } else if next == Some("[") {
            stars_before(texts, index, names, usize::MAX, Reading::Cast, true) == 0
                && close_of(texts, index + 1)
                    .is_some_and(|close| ends_one_dereference(texts, close + 1))
        } else {
            let closing = texts[index + 1..]
                .iter()
                .take_while(|text| **text == ")")
                .count();
            // Rule 74m: exactly one `*` up to the nearest cast group (so
            // `*(T *)q`, a dereference of the converted value, refuses) and
            // exactly one through every cast group (so `*(T *)*q`, a second
            // dereference, refuses).
            [Reading::Operand, Reading::Cast]
                .into_iter()
                .all(|reading| {
                    [false, true].into_iter().all(|through| {
                        stars_before(texts, index, names, closing, reading, through) == 1
                    })
                })
                && next != Some(".")
                && ends_one_dereference(texts, index + 1)
                // Rule 74s: and no group enclosing the root is dereferenced
                // (so `*(*q + 1)`, a second dereference, refuses).
                && !outside_dereference(texts, index, names)
        };
        if !root {
            return None;
        }
        // Rule 74y: inside a subscript's brackets whose subscripted operand
        // is not a declared pointer, the root's value may be the pointer the
        // subscript dereferences (`n [ * q ]`), a second dereference.
        if inside_undecided_subscript(texts, index, names) {
            return None;
        }
        // Past the member and subscript roots, `root` read exactly one `*`.
        if arrow_at(texts, index + 1) || (next != Some("[") && pointee_member(texts, index)) {
            push_once(&mut read.arrow_roots, text);
        }
        push_once(&mut read.bases, text);
        index += 1;
    }
    Some(read)
}

/// Rule 74y: what [`subscript_index`] read around an untracked root.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SubscriptIndex {
    /// The root fills no subscript's brackets, or the subscripted operand is
    /// a declared pointer, so the root is its index: the other tests'
    /// reading stands.
    None,
    /// `n [ p ]`, `1 [ ( T * ) p ]`, `n [ p + k ]`: the root may be the
    /// pointer the subscript dereferences, a base.
    Base,
    /// The root is a term of a sum in the brackets whose other operands the
    /// reader cannot classify (`n [ p + a ]`): family S refuses.
    Unclassified,
}

/// Rule 74y: whether the operand subscripted by the `[` at `open` is a name
/// the declaration reader declares as a pointer or an array
/// ([`NameFacts::declared_pointer`]), so the brackets hold the index. A
/// member name (after `.` or `- >`) and every other operand are undecided.
fn subscripted_pointer(texts: &[&str], open: usize, names: &impl NameFacts) -> bool {
    let Some(operand) = open.checked_sub(1) else {
        return false;
    };
    let member = operand
        .checked_sub(1)
        .is_some_and(|before| texts[before] == ".")
        || operand
            .checked_sub(2)
            .is_some_and(|before| arrow_at(texts, before));
    super::is_identifier(texts[operand]) && !member && names.declared_pointer(texts[operand])
}

/// Rule 74y: the innermost bracket (`(` or `[`) around `start`, its matching
/// closer, and whether it is a `[`.
fn enclosing_bracket(texts: &[&str], start: usize) -> Option<(usize, usize, bool)> {
    let mut depth = 0usize;
    for at in (0..start).rev() {
        match texts[at] {
            ")" | "]" => depth += 1,
            "(" | "[" if depth == 0 => {
                return close_of(texts, at).map(|close| (at, close, texts[at] == "["));
            }
            "(" | "[" => depth -= 1,
            _ => {}
        }
    }
    None
}

/// Card RETURN-FAMILY-UNTRACKED-REVERSED-SUBSCRIPT (rule 74y): whether the
/// untracked, non-scalar root at `index` fills the brackets of a subscript
/// `X [ … ]`. C11 6.5.2.1p2 defines `E1 [ E2 ]` as `( * ( ( E1 ) + ( E2 ) ) )`,
/// so the pointer may stand on either side: `1 [ p ]`, `n [ p ]` and
/// `n [ ( T * ) p ]` dereference `p` as `p [ 1 ]` does. The walk keeps a span
/// `lo..=hi`, starting at the root, and widens it as rule 74w's does: through
/// a group `cast_semantics::type_group_open` reads as a type before it, a `(`
/// and `)` right around it, and a parenthesised additive group around it. It
/// ends at a `[` and `]` right around the span, or at a sum whose innermost
/// bracket is a `[` (`n [ p + k ]`). The root is then the index only when the
/// subscripted operand is a declared pointer ([`subscripted_pointer`]); with
/// an integer `X` it is the pointer, and with an undecided `X` both are
/// bases (`X` is already one when it is untracked). A sum crossed on the way
/// whose other operands [`integer_operands`] does not accept, or whose root
/// side is not additive, is [`SubscriptIndex::Unclassified`] and refuses, as
/// rule 74w refuses (`QCore.ReturnFamilyUntrackedReversedSubscript`).
fn subscript_index(texts: &[&str], index: usize, names: &impl NameFacts) -> SubscriptIndex {
    let (mut lo, mut hi) = (index, index);
    let mut classified = true;
    let bracket = loop {
        if let Some(open) = lo
            .checked_sub(1)
            .filter(|previous| texts[*previous] == ")")
            .and_then(|previous| crate::cast_semantics::type_group_open(texts, previous))
        {
            lo = open;
            continue;
        }
        let left = lo.checked_sub(1).map(|previous| texts[previous]);
        let right = texts.get(hi + 1).copied();
        if left == Some("[") && right == Some("]") {
            break lo - 1;
        }
        if left == Some("(") && right == Some(")") {
            lo -= 1;
            hi += 1;
            continue;
        }
        // Rule 74w's operator test: binary on the left, never `- >`, never
        // a `*`.
        let left_binary =
            matches!(left, Some("+" | "-" | "/" | "%")) && lo >= 2 && operand_end(texts[lo - 2]);
        let right_operator =
            matches!(right, Some("+" | "-" | "/" | "%")) && !arrow_at(texts, hi + 1);
        if !((left_binary || matches!(left, Some("(" | "[")))
            && (right_operator || matches!(right, Some(")" | "]"))))
        {
            return SubscriptIndex::None;
        }
        let Some((open, close, square)) = enclosing_bracket(texts, lo) else {
            return SubscriptIndex::None;
        };
        let clean_left = (left_binary && matches!(left, Some("+" | "-"))) || lo == open + 1;
        let clean_right = (right_operator && matches!(right, Some("+" | "-"))) || hi + 1 == close;
        if !(clean_left
            && clean_right
            && integer_operands(&texts[open + 1..lo], names)
            && integer_operands(&texts[hi + 1..close], names))
        {
            classified = false;
        }
        if square {
            break open;
        }
        lo = open;
        hi = close;
    };
    if subscripted_pointer(texts, bracket, names) {
        SubscriptIndex::None
    } else if classified {
        SubscriptIndex::Base
    } else {
        SubscriptIndex::Unclassified
    }
}

/// Rule 74y: whether a `[` enclosing the may-bind root at `index` subscripts
/// an operand that is not a declared pointer ([`subscripted_pointer`]). Then
/// the bracket's value may be the pointer the subscript dereferences, and
/// that pointer is computed from the value the root's one dereference reads
/// (`n [ * q ]` is `* ( n + * q )`), a second dereference. Only refuses.
fn inside_undecided_subscript(texts: &[&str], index: usize, names: &impl NameFacts) -> bool {
    let mut depth = 0usize;
    for at in (0..index).rev() {
        match texts[at] {
            ")" | "]" => depth += 1,
            "(" | "[" if depth > 0 => depth -= 1,
            "[" if !subscripted_pointer(texts, at, names) => return true,
            _ => {}
        }
    }
    false
}

/// Whether `texts` contains any short-circuiting connective (`?`, `&&`, `||`).
fn has_short_circuit_connective(texts: &[&str]) -> bool {
    texts.iter().enumerate().any(|(index, text)| {
        *text == "?" || (matches!(*text, "&" | "|") && texts.get(index + 1) == Some(text))
    })
}

/// Family K's shape: the casts (`true` for a pointer target), in order, and
/// the half-open token span of the whole call they convert.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CastCall {
    pub(crate) pointer_targets: Vec<bool>,
    pub(crate) call: (usize, usize),
}

/// `start..end` with every enclosing pair of parentheses removed.
fn strip_group(texts: &[&str], mut start: usize, mut end: usize) -> (usize, usize) {
    while end > start + 1 && texts[start] == "(" && close_of(texts, start) == Some(end - 1) {
        start += 1;
        end -= 1;
    }
    (start, end)
}

/// Read `( T1 ) … ( Tn ) CALL ( … )`, possibly parenthesised at any level,
/// with at least one cast or one pair of parentheses (the bare whole call is
/// W4's and W43's), every `Ti` a type name the reader resolves, and `CALL` a
/// name followed by its argument list closing at the end.
pub(crate) fn cast_call(texts: &[&str], names: &impl NameFacts) -> Option<CastCall> {
    let (mut start, mut end) = strip_group(texts, 0, texts.len());
    let parenthesised = start > 0;
    let mut pointer_targets = Vec::new();
    while texts.get(start) == Some(&"(") {
        let close = close_of(texts, start)?;
        if close + 1 >= end {
            return None;
        }
        pointer_targets.push(cast_target(&texts[start + 1..close], names)?);
        (start, end) = strip_group(texts, close + 1, end);
    }
    if pointer_targets.is_empty() && !parenthesised {
        return None;
    }
    let callee = *texts.get(start)?;
    if !super::is_identifier(callee)
        || TYPE_OPERATORS.contains(&callee)
        || texts.get(start + 1) != Some(&"(")
        || close_of(texts, start + 1)? + 1 != end
    {
        return None;
    }
    Some(CastCall {
        pointer_targets,
        call: (start, end),
    })
}

/// The parser's facts, as family S and K read them.
struct ParserNames<'p, 'a> {
    parser: &'p Parser<'a>,
    /// Rule 74h: read only when a `)` before a `*` or `&` is no resolved cast.
    objects: OnceCell<BTreeSet<String>>,
}

impl<'p, 'a> ParserNames<'p, 'a> {
    fn new(parser: &'p Parser<'a>) -> Self {
        Self {
            parser,
            objects: OnceCell::new(),
        }
    }
}

impl NameFacts for ParserNames<'_, '_> {
    fn untracked(&self, name: &str) -> bool {
        self.parser.typed_bases.never_bound(name)
    }

    fn declared_scalar(&self, name: &str) -> bool {
        self.parser.typed_types.declared_is_scalar(name)
    }

    fn type_name(&self, words: &[&str]) -> bool {
        self.parser.typed_model.never_variably_modified(words)
    }

    fn declared_pointer(&self, name: &str) -> bool {
        self.parser.typed_types.pointer_kind(name).is_some()
    }

    /// Rule 74f's set, read from the unit's token stream as the publication
    /// facts read it. With no body located it is empty, so every `( name )`
    /// is undecided, which keeps both readings' refusals.
    fn objects(&self) -> &BTreeSet<String> {
        self.objects.get_or_init(|| {
            let parser = self.parser;
            let start = parser.owned_out_body_start;
            let Some(end) = super::matching(parser.tokens, start, "{", "}") else {
                return BTreeSet::new();
            };
            let unit = parser
                .tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<Vec<_>>();
            let (declared, _) = crate::publication::body_declarations(&unit[start + 1..end]);
            crate::publication::value_names(
                &unit,
                &declared,
                &crate::publication::file_scope_objects(&unit),
                &parser.formal_parameters,
            )
        })
    }
}

impl Parser<'_> {
    /// The hook `return_expression_instruction` calls last. `Some` is the
    /// evaluation node and whether the exit escapes the reserved place; `None`
    /// keeps the return-position refusal.
    pub(super) fn return_family_instruction(
        &mut self,
        expression: &[Token],
        texts: &[&str],
        line: usize,
    ) -> Option<(LegacyInstruction, bool)> {
        let decided = self.return_family_decision(expression, texts, line);
        #[cfg(feature = "indirect-census")]
        if !self.admit_derived_returns
            && let Some((instruction, escapes)) = &decided
        {
            census::record(&self.census_function, line, texts, instruction, *escapes);
        }
        decided
    }

    /// Card RETURN-CAST-CALL-OWNED-RESULT-ACTUALS (rule 12i's cast form):
    /// family K's cast of a whole call, with at least one cast (parentheses
    /// alone are not a cast).
    pub(super) fn family_k_cast_call(&self, texts: &[&str]) -> Option<CastCall> {
        cast_call(texts, &ParserNames::new(self)).filter(|shape| !shape.pointer_targets.is_empty())
    }

    /// Card FQ-82 (rule 12i's cast form): the span of the whole call family
    /// K reads under its casts, when `texts` is family K's shape with at
    /// least one cast (parentheses alone are not a cast).
    pub(super) fn family_k_cast_call_span(&self, texts: &[&str]) -> Option<(usize, usize)> {
        self.family_k_cast_call(texts).map(|shape| shape.call)
    }

    fn return_family_decision(
        &mut self,
        expression: &[Token],
        texts: &[&str],
        line: usize,
    ) -> Option<(LegacyInstruction, bool)> {
        let shape = cast_call(texts, &ParserNames::new(self));
        if let Some(shape) = shape {
            return self.cast_call_instruction(expression, texts, line, &shape);
        }
        if !self.return_facts.scalar_result
            || descriptor_custody::value_carries_descriptor(texts, &self.descriptor_names).is_some()
        {
            return None;
        }
        if let Some(read) = scalar_read(texts, &ParserNames::new(self)) {
            return Some((
                LegacyInstruction::IndirectScalarAccess {
                    typed_alternative: None,
                    // Card UNREAD-MEMBER-SPELLINGS: a scalar read through a base of
                    // a record class reads a member of that record, `p[i].f` as
                    // `p->f`; a base of no class carries no obligation.
                    alias_reads: read
                        .arrow_roots
                        .iter()
                        .chain(
                            read.bases
                                .iter()
                                .filter(|base| !read.arrow_roots.contains(base)),
                        )
                        .filter_map(|root| self.read_alias(Some(root)))
                        .collect(),
                    bases: read.bases,
                    destination: None,
                    frame: None,
                    chains: Vec::new(),
                    borrowed_destination: false,
                    readback: None,
                },
                false,
            ));
        }
        // Card W45-RETURN-BOUND-BASE-POSITIONS (Part C): unconditional chained
        // scalar member reads through a bound (or untracked) base
        // (`rkb->rkb_rsal->rsal_cnt`), carrying W44-INDIRECT-CHAIN-ACCESS link
        // obligations for every dereferenced link. Short-circuiting
        // expressions (`?`, `&&`, `||`) are excluded here so Part B desugars
        // them through the condition/branch route instead.
        if !has_short_circuit_connective(texts)
            && !super::contains_call(expression)
            && !super::contains_braces(expression)
            && let Some(mut chained) = crate::indirect_chain_access::chain_condition(
                texts,
                &self.typed_model,
                &self.typed_types,
                &self.typed_bases,
            )
        {
            super::bound_untracked_store_address_route::mark_scalar_chains(
                self,
                &mut chained.chains,
            );
            return Some((self.chain_access_instruction(chained, false), false));
        }
        None
    }

    /// Card **W45-RETURN-BOUND-BASE-POSITIONS** (Part B): desugar a
    /// short-circuiting scalar-result `return` expression (`*str == '+' ||
    /// *str == '-'`, `p && p->flag`, `cond ? p->a : p->b`, `!(*str == '+' ||
    /// *str == '-')`, or a scalar-cast connective `(int)(...)`) through the
    /// condition/branch route (constraint 5h), so each dereference of a bound
    /// base is checked only on the edge C evaluates it and the two exits join
    /// into a custody-free `NoOp` return.
    ///
    /// Consulted only after every earlier return route (including `scalar_read`,
    /// `typed_return_instruction`, and `typed_connective_return`) has declined.
    /// Fails closed and restores full probe state on any refusal.
    pub(super) fn return_bound_base_connective_desugar(
        &mut self,
        expression: &[Token],
        line: usize,
    ) -> Option<super::Statement> {
        if !self.return_facts.scalar_result
            || expression.is_empty()
            || super::contains_call(expression)
            || super::contains_braces(expression)
            || self.opaque_callee(expression)
        {
            return None;
        }
        let texts = expression
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if !has_short_circuit_connective(&texts)
            || (0..texts.len()).any(|index| {
                matches!(texts[index], "," | ";")
                    || (texts[index] == "=" && is_assignment(&texts, index))
                    || (texts[index] == "?" && texts.get(index + 1) == Some(&":"))
            })
            || Token::contains_step(expression)
            || descriptor_custody::value_carries_descriptor(&texts, &self.descriptor_names)
                .is_some()
        {
            return None;
        }
        let (mut start, mut end) = strip_group(&texts, 0, texts.len());
        let names = ParserNames::new(self);
        while texts.get(start) == Some(&"(") {
            let Some(close) = close_of(&texts, start) else {
                break;
            };
            if close + 1 < end && cast_target(&texts[start + 1..close], &names) == Some(false) {
                (start, end) = strip_group(&texts, close + 1, end);
            } else {
                break;
            }
        }
        let inner = &expression[start..end];
        let inner_texts = &texts[start..end];
        if inner.is_empty() || !has_short_circuit_connective(inner_texts) {
            return None;
        }
        let saved = self.probe_state();
        let uses = self.typed_position_uses.get();
        let plan = self.condition_plan(inner, super::condition_desugar::Position::Branch);
        self.typed_position_uses.set(uses);
        let Ok(plan) = plan else {
            self.restore_probe_state(&saved);
            return None;
        };
        let writes = self.expression_writes(expression);
        Some(super::Statement::Block(vec![
            super::Statement::If {
                line,
                condition_supported: false,
                condition_call: None,
                condition_access: None,
                writes: writes.clone(),
                null_condition: None,
                distinct_condition: None,
                element_condition: None,
                condition_plan: Some(Box::new(plan)),
                cell_test: None,
                correlation: None,
                then_body: Vec::new(),
                else_body: Vec::new(),
            },
            super::Statement::Return {
                line,
                expression_supported: true,
                writes,
                returned_place: None,
                returned_evaluation: None,
                returned_evaluation_escapes: false,
                returns_null_constant: false,
            },
        ]))
    }

    /// Family K: classify the converted call as W4 classifies a whole call,
    /// and take the answer only on the grounds in the module header.
    fn cast_call_instruction(
        &mut self,
        expression: &[Token],
        texts: &[&str],
        line: usize,
        shape: &CastCall,
    ) -> Option<(LegacyInstruction, bool)> {
        if !return_call::place_is_unspelled(self.tokens, return_call::RETURN_RESULT_PLACE) {
            return None;
        }
        let (start, end) = shape.call;
        let callee = texts[start];
        let call = &expression[start..end];
        let call_texts = &texts[start..end];
        // The callee spellings W43 keeps out of the lowering (type operators
        // and constants) are kept out here too.
        if !return_call::lowers_refused_whole_call(call, call_texts, true) {
            return None;
        }
        let mut synthetic = Vec::with_capacity(call.len() + 2);
        synthetic.extend(return_call::assignment_prefix(line));
        synthetic.extend_from_slice(call);
        // Card GAPO-RETURN-CORRECTNESS (rule 15x): the whole probe state.
        let restore = self.probe_state();
        let instruction = self.classify_simple(&synthetic);
        // Card GAPO-RETURN-CORRECTNESS (rule 15z): rule 12h's H-U0.
        let instruction = self
            .uncast_returned_call(
                &return_call::assignment_prefix(line),
                call,
                &instruction,
                &restore,
            )
            .unwrap_or(instruction);
        let admitted = match &instruction {
            LegacyInstruction::Unknown { .. } => {
                // Re-attribution: the classifier's own refusal, deciding
                // nothing, with the probe state restored.
                self.restore_probe_state(&restore);
                return Some((instruction, false));
            }
            LegacyInstruction::ContractCall {
                destination: Some(destination),
                contract,
                ..
            } if destination == return_call::RETURN_RESULT_PLACE => {
                if shape.pointer_targets.is_empty() {
                    // Parentheses only: W4's own admission.
                    return_call::escapes_only_fresh_custody(contract.result)
                        || (self.admit_derived_returns
                            && matches!(contract.result, ResourceReturnMode::Derived { .. }))
                } else {
                    match contract.result {
                        ResourceReturnMode::None => true,
                        ResourceReturnMode::Owned { .. } => {
                            shape.pointer_targets.iter().all(|pointer| *pointer)
                                && super::declared_abi::declares_object_pointer_result(
                                    &self
                                        .tokens
                                        .iter()
                                        .map(|token| token.text.as_str())
                                        .collect::<Vec<_>>(),
                                    callee,
                                )
                        }
                        ResourceReturnMode::Reallocated { .. }
                        | ResourceReturnMode::Removed { .. }
                        | ResourceReturnMode::Derived { .. }
                        | ResourceReturnMode::ArenaOrOwned { .. } => false,
                    }
                }
            }
            _ => false,
        };
        if admitted {
            Some((instruction, true))
        } else {
            self.restore_probe_state(&restore);
            None
        }
    }
}

/// Census only (card W45-RETURN-EXPRESSION-FAMILIES): one JSON line per
/// `return` this module decided, written after the decision and read by
/// nothing but the card's attribution scripts. Compiled out with the
/// `indirect-census` feature off; with it on, the audit's artifacts are
/// unchanged.
#[cfg(feature = "indirect-census")]
pub(crate) mod census {
    use std::fs::File;
    use std::io::{BufWriter, Write};
    use std::sync::Mutex;

    use super::LegacyInstruction;

    /// The environment variable naming the stream.
    pub const RETURN_FAMILY_CENSUS_PATH: &str = "QCORE_RETURN_FAMILY_CENSUS";

    static SINK: Mutex<Option<Option<BufWriter<File>>>> = Mutex::new(None);

    #[derive(serde::Serialize)]
    struct Record<'a> {
        unit_seq: u64,
        function: &'a str,
        line: usize,
        /// `scalar-read`, `cast-call-lowered` or `cast-call-admitted`.
        family: &'static str,
        tokens: &'a [&'a str],
        /// The read node's bases, or the admitted call's callee.
        subjects: Vec<String>,
    }

    pub(crate) fn record(
        function: &str,
        line: usize,
        tokens: &[&str],
        instruction: &LegacyInstruction,
        escapes: bool,
    ) {
        if std::env::var_os(RETURN_FAMILY_CENSUS_PATH).is_none() {
            return;
        }
        let (family, subjects) = match instruction {
            LegacyInstruction::IndirectScalarAccess { bases, .. } => ("scalar-read", bases.clone()),
            LegacyInstruction::ContractCall { function, .. } if escapes => {
                ("cast-call-admitted", vec![function.clone()])
            }
            _ => ("cast-call-lowered", Vec::new()),
        };
        let record = Record {
            unit_seq: crate::indirect_census::unit_seq(),
            function,
            line,
            family,
            tokens,
            subjects,
        };
        let Ok(mut guard) = SINK.lock() else {
            return;
        };
        let opened = guard.get_or_insert_with(|| {
            let path = std::env::var_os(RETURN_FAMILY_CENSUS_PATH)?;
            File::create(path).ok().map(BufWriter::new)
        });
        let Some(writer) = opened.as_mut() else {
            return;
        };
        if let Ok(line) = serde_json::to_string(&record) {
            let _ = writeln!(writer, "{line}");
            let _ = writer.flush();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_star_cast.rs"]
mod star_cast_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_deref_cast.rs"]
mod deref_cast_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_star_outside.rs"]
mod star_outside_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_untracked_deref_cast.rs"]
mod untracked_deref_cast_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_untracked_member_cast.rs"]
mod untracked_member_cast_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_untracked_arith_access.rs"]
mod untracked_arith_access_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_untracked_reversed_subscript.rs"]
mod untracked_reversed_subscript_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_untracked_conditional_access.rs"]
mod untracked_conditional_access_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_arith_walk_conditional.rs"]
mod arith_walk_conditional_tests;

/// Rule 74z: the exact value of an integer constant expression condition.
#[path = "legacy_return_family_constant.rs"]
mod constant;

/// Rule 74z's constant-condition decision, shared with rule 114's top-level
/// ternary return desugaring (`legacy_return_ternary.rs`).
pub(super) fn constant_condition(texts: &[&str]) -> Option<bool> {
    constant::constant_condition(texts)
}

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_conditional_constant.rs"]
mod conditional_constant_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_resolved_qualified_cast.rs"]
mod resolved_qualified_cast_tests;

#[cfg(test)]
#[path = "../tests/unit/legacy_return_family_untaken_arm_direct_bases.rs"]
mod untaken_arm_direct_bases_tests;
