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

//! Card **SLOT-NULL-TEST-ORDINARY-BUILDS**: null-test refinement of a declared
//! `Out` slot (`*NAME`) in ordinary builds, with fail-closed guards for
//! non-`Out` formals, uninitialized slots, and reassigned/aliased/shadowed
//! slot pointers.
//!
//! The Lean model is `QCore.SlotNullTestOrdinaryBuilds`.

use crate::typed_field_access::is_name;

/// Whether a null test `*NAME` is eligible to lower to `BranchOnNull` on
/// `*NAME` (`QCore.SlotNullTestOrdinaryBuilds.slotEligible`).
#[must_use]
pub fn slot_eligible(
    is_out_formal: bool,
    reassigned_or_addressed: bool,
    aliased_or_shadowed: bool,
) -> bool {
    is_out_formal && !reassigned_or_addressed && !aliased_or_shadowed
}

/// Abstract binding of an out-slot place `*NAME` entering `BranchOnNull`
/// (`QCore.SlotNullTestOrdinaryBuilds.SlotBinding`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotBinding {
    Unwritten,
    NullConst,
    LiveNonNull,
    LiveNullable,
    AmbiguousOrUnknown,
}

/// Edge refinement outcome for `BranchOnNull` on `*NAME`
/// (`QCore.SlotNullTestOrdinaryBuilds.SlotRefinement`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotRefinement {
    RefinedNull,
    RefinedNonNull,
    Infeasible,
    Unknown,
}

/// Refine `binding` along the edge where `assume_null` states whether `*NAME`
/// is assumed NULL (`true`) or non-NULL (`false`)
/// (`QCore.SlotNullTestOrdinaryBuilds.refineSlot`).
#[must_use]
pub fn refine_slot(binding: SlotBinding, assume_null: bool) -> SlotRefinement {
    match (binding, assume_null) {
        (SlotBinding::Unwritten | SlotBinding::AmbiguousOrUnknown, _) => SlotRefinement::Unknown,
        (SlotBinding::NullConst, true) => SlotRefinement::RefinedNull,
        (SlotBinding::NullConst, false) => SlotRefinement::Infeasible,
        (SlotBinding::LiveNonNull, true) => SlotRefinement::Infeasible,
        (SlotBinding::LiveNonNull, false) => SlotRefinement::RefinedNonNull,
        (SlotBinding::LiveNullable, true) => SlotRefinement::RefinedNull,
        (SlotBinding::LiveNullable, false) => SlotRefinement::RefinedNonNull,
    }
}

/// Combined ordinary-build decision: `(refinement, records_deref_premise)`
/// (`QCore.SlotNullTestOrdinaryBuilds.slotTestDecision`).
#[must_use]
pub fn slot_test_decision(
    is_out_formal: bool,
    reassigned_or_addressed: bool,
    aliased_or_shadowed: bool,
    binding: SlotBinding,
    assume_null: bool,
) -> (SlotRefinement, bool) {
    if slot_eligible(is_out_formal, reassigned_or_addressed, aliased_or_shadowed) {
        (refine_slot(binding, assume_null), true)
    } else {
        (SlotRefinement::Unknown, false)
    }
}

/// The Lean `eligibilityVectors`: `(is_out_formal, reassigned_or_addressed,
/// aliased_or_shadowed, eligible)`.
#[cfg(test)]
pub(crate) const ELIGIBILITY_VECTORS: &[(bool, bool, bool, bool)] = &[
    (true, false, false, true),
    (false, false, false, false),
    (true, true, false, false),
    (true, false, true, false),
    (true, true, true, false),
    (false, true, false, false),
    (false, false, true, false),
    (false, true, true, false),
];

/// The Lean `refinementVectors`: `(binding, assume_null, outcome)`.
#[cfg(test)]
pub(crate) const REFINEMENT_VECTORS: &[(SlotBinding, bool, SlotRefinement)] = &[
    (SlotBinding::Unwritten, true, SlotRefinement::Unknown),
    (SlotBinding::Unwritten, false, SlotRefinement::Unknown),
    (
        SlotBinding::AmbiguousOrUnknown,
        true,
        SlotRefinement::Unknown,
    ),
    (
        SlotBinding::AmbiguousOrUnknown,
        false,
        SlotRefinement::Unknown,
    ),
    (SlotBinding::NullConst, true, SlotRefinement::RefinedNull),
    (SlotBinding::NullConst, false, SlotRefinement::Infeasible),
    (SlotBinding::LiveNonNull, true, SlotRefinement::Infeasible),
    (
        SlotBinding::LiveNonNull,
        false,
        SlotRefinement::RefinedNonNull,
    ),
    (SlotBinding::LiveNullable, true, SlotRefinement::RefinedNull),
    (
        SlotBinding::LiveNullable,
        false,
        SlotRefinement::RefinedNonNull,
    ),
];

fn is_non_type_keyword(word: &str) -> bool {
    matches!(
        word,
        "return" | "else" | "do" | "case" | "goto" | "sizeof" | "if" | "while" | "for" | "switch"
    )
}

fn is_null_lit(word: &str) -> bool {
    matches!(word, "0" | "NULL")
}

/// Whether `body` (the token texts strictly inside the function's `{ ... }`)
/// shadows `name` with a local declaration, takes `&name[...]` (aliasing the
/// slot pointer), or copies/aliases the undereferenced slot pointer `name`
/// on the RHS of an assignment or initializer (`alias = name`,
/// `void **alias = name`, `alias = (void **)name`, `alias = name + k`).
pub(crate) fn slot_pointer_aliased_or_shadowed(body: &[&str], name: &str) -> bool {
    for (index, &token) in body.iter().enumerate() {
        if token != name {
            continue;
        }
        let prev = index.checked_sub(1).and_then(|i| body.get(i).copied());
        let next = body.get(index + 1).copied();
        // Member names (`p->out`, `s.out`) are not references to the formal.
        if matches!(prev, Some("->" | ".")) {
            continue;
        }
        // `&out[i]` takes an alias of the slot pointer (skipped by
        // `CallerFormals::writes`, which treats `&P[I]` as a member address).
        if prev == Some("&") && next == Some("[") {
            return true;
        }
        // Local shadowing declaration: `T out` or `T *out` / `T **out`.
        if is_local_shadow_declaration(body, index) {
            return true;
        }
        // Dereferenced uses (`*out`, `(*out)`, `out[i]`) access the slot's
        // contents rather than aliasing the slot pointer itself.
        if is_dereferenced_use(body, index) || next == Some("[") {
            continue;
        }
        // Null/boolean comparison of `out` itself (`out == 0`, `out != NULL`,
        // `!out`) does not alias `out`.
        if is_null_comparison_operand(body, index) {
            continue;
        }
        // Undereferenced `out` on the RHS of a plain assignment/initializer
        // (outside a function-call argument list) aliases the slot pointer.
        if on_assignment_rhs_outside_call(body, index) {
            return true;
        }
    }
    false
}

/// Whether `body[index]` is declared as a local variable shadowing the formal
/// (`T name`, `T *name`, `T **name`).
fn is_local_shadow_declaration(body: &[&str], index: usize) -> bool {
    let Some(mut cursor) = index.checked_sub(1) else {
        return false;
    };
    while matches!(body[cursor], "*" | "const" | "volatile" | "restrict") {
        let Some(prev) = cursor.checked_sub(1) else {
            return false;
        };
        cursor = prev;
    }
    let word = body[cursor];
    is_name(word) && !is_non_type_keyword(word)
}

/// Whether `body[index]` is immediately dereferenced as `*name` or `(*name)`.
fn is_dereferenced_use(body: &[&str], index: usize) -> bool {
    let Some(mut cursor) = index.checked_sub(1) else {
        return false;
    };
    while body[cursor] == "(" {
        let Some(prev) = cursor.checked_sub(1) else {
            return false;
        };
        cursor = prev;
    }
    body[cursor] == "*"
}

/// Whether `body[index]` is the operand of `!name`, `name == 0/NULL`,
/// `name != 0/NULL`, `0/NULL == name`, or `0/NULL != name`.
fn is_null_comparison_operand(body: &[&str], index: usize) -> bool {
    let prev = index.checked_sub(1).and_then(|i| body.get(i).copied());
    if prev == Some("!") {
        return true;
    }
    // `name == 0`, `name != NULL` (fused or unfused `=` `=` / `!` `=`).
    match (
        body.get(index + 1).copied(),
        body.get(index + 2).copied(),
        body.get(index + 3).copied(),
    ) {
        (Some("==" | "!="), Some(lit), _) if is_null_lit(lit) => return true,
        (Some("=" | "!"), Some("="), Some(lit)) if is_null_lit(lit) => return true,
        _ => {}
    }
    // `0 == name`, `NULL != name`.
    if index >= 2 {
        match (body[index - 2], body[index - 1]) {
            (lit, "==" | "!=") if is_null_lit(lit) => return true,
            _ => {}
        }
    }
    if index >= 3 {
        match (body[index - 3], body[index - 2], body[index - 1]) {
            (lit, "=" | "!", "=") if is_null_lit(lit) => return true,
            _ => {}
        }
    }
    false
}

/// Whether `body[index]` appears on the RHS of a plain assignment or
/// initializer (`=`, not `==`/`!=`/`<=`/`>=`) within the current statement,
/// and is not inside a function-call argument list (`helper(out)`).
fn on_assignment_rhs_outside_call(body: &[&str], index: usize) -> bool {
    let mut paren_depth = 0usize;
    let mut cursor = index;
    while cursor > 0 {
        cursor -= 1;
        match body[cursor] {
            ";" | "{" | "}" => return false,
            ")" => paren_depth += 1,
            "(" => {
                if paren_depth > 0 {
                    paren_depth -= 1;
                } else {
                    // Unmatched `(` enclosing `body[index]`: if preceded by a
                    // callee identifier, `body[index]` is a call argument, not
                    // a direct assignment RHS.
                    let before = cursor.checked_sub(1).and_then(|i| body.get(i).copied());
                    if before.is_some_and(|w| is_name(w) && !is_non_type_keyword(w)) {
                        return false;
                    }
                }
            }
            "=" if paren_depth == 0 => {
                let before = cursor.checked_sub(1).and_then(|i| body.get(i).copied());
                let after = body.get(cursor + 1).copied();
                let is_comparison =
                    matches!(before, Some("=" | "!" | "<" | ">")) || after == Some("=");
                if !is_comparison {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAN: &str = include_str!("../../../proof/QCore/SlotNullTestOrdinaryBuilds.lean");

    fn lean_binding(binding: SlotBinding) -> &'static str {
        match binding {
            SlotBinding::Unwritten => ".unwritten",
            SlotBinding::NullConst => ".nullConst",
            SlotBinding::LiveNonNull => ".liveNonNull",
            SlotBinding::LiveNullable => ".liveNullable",
            SlotBinding::AmbiguousOrUnknown => ".ambiguousOrUnknown",
        }
    }

    fn lean_refinement(refinement: SlotRefinement) -> &'static str {
        match refinement {
            SlotRefinement::RefinedNull => ".refinedNull",
            SlotRefinement::RefinedNonNull => ".refinedNonNull",
            SlotRefinement::Infeasible => ".infeasible",
            SlotRefinement::Unknown => ".unknown",
        }
    }

    #[test]
    fn eligibility_vectors_hold_and_match_lean() {
        for &(o, r, a, expected) in ELIGIBILITY_VECTORS {
            assert_eq!(slot_eligible(o, r, a), expected);
        }
        let header = "def eligibilityVectors : List (Bool \u{d7} Bool \u{d7} Bool \u{d7} Bool) := [";
        let start = LEAN.find(header).expect("eligibilityVectors in Lean") + header.len();
        let body = &LEAN[start..];
        let end = body.find("\n]").expect("end of eligibilityVectors");
        let rows = body[..end]
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| line.trim_end_matches(',').to_owned())
            .collect::<Vec<_>>();
        let rust = ELIGIBILITY_VECTORS
            .iter()
            .map(|(o, r, a, e)| format!("({o}, {r}, {a}, {e})"))
            .collect::<Vec<_>>();
        assert_eq!(rows, rust);
    }

    #[test]
    fn refinement_vectors_hold_and_match_lean() {
        for &(b, n, expected) in REFINEMENT_VECTORS {
            assert_eq!(refine_slot(b, n), expected);
        }
        let header = "def refinementVectors : List (SlotBinding \u{d7} Bool \u{d7} SlotRefinement) := [";
        let start = LEAN.find(header).expect("refinementVectors in Lean") + header.len();
        let body = &LEAN[start..];
        let end = body.find("\n]").expect("end of refinementVectors");
        let rows = body[..end]
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| line.trim_end_matches(',').to_owned())
            .collect::<Vec<_>>();
        let rust = REFINEMENT_VECTORS
            .iter()
            .map(|(b, n, r)| format!("({}, {n}, {})", lean_binding(*b), lean_refinement(*r)))
            .collect::<Vec<_>>();
        assert_eq!(rows, rust);
    }

    #[test]
    fn aliasing_and_shadowing_token_checks() {
        // Clean uses: dereference, helper call, null check of slot pointer.
        assert!(!slot_pointer_aliased_or_shadowed(
            &[
                "*", "out", "=", "q_alloc", "(", ")", ";", "if", "(", "*", "out", ")", "{", "}"
            ],
            "out"
        ));
        assert!(!slot_pointer_aliased_or_shadowed(
            &["int", "rc", "=", "helper", "(", "out", ")", ";"],
            "out"
        ));
        assert!(!slot_pointer_aliased_or_shadowed(
            &["void", "*", "p", "=", "*", "out", ";"],
            "out"
        ));
        assert!(!slot_pointer_aliased_or_shadowed(
            &["if", "(", "out", "!", "=", "0", ")", "{", "}"],
            "out"
        ));
        // Aliased / shadowed uses: all refused.
        assert!(slot_pointer_aliased_or_shadowed(
            &["void", "*", "*", "alias", "=", "out", ";"],
            "out"
        ));
        assert!(slot_pointer_aliased_or_shadowed(
            &["alias", "=", "out", ";"],
            "out"
        ));
        assert!(slot_pointer_aliased_or_shadowed(
            &["alias", "=", "(", "void", "*", "*", ")", "out", ";"],
            "out"
        ));
        assert!(slot_pointer_aliased_or_shadowed(
            &["alias", "=", "&", "out", "[", "0", "]", ";"],
            "out"
        ));
        assert!(slot_pointer_aliased_or_shadowed(
            &["void", "*", "*", "out", "=", "&", "local", ";"],
            "out"
        ));
        assert!(slot_pointer_aliased_or_shadowed(
            &["int", "out", "=", "0", ";"],
            "out"
        ));
    }
}
