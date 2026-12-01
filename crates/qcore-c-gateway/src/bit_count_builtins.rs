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

//! Card **K2-BUILTIN-BIT-COUNTS** (gateway rule 94), on the user's decision
//! of 2026-11-28 (option (a), obligation-bearing): a call of a bit-count
//! builtin `__builtin_c{l,t}z{,l,ll}(x)` is custody-neutral where the path
//! proves `x ≠ 0`, and only there.
//!
//! # The builtins and where they are modelled
//!
//! GCC and Clang define `__builtin_clz(x)` / `__builtin_ctz(x)` (and the
//! `l`/`ll` widths) as the count of leading / trailing zero bits of an
//! unsigned operand, with an **undefined result when `x = 0`**. They read no
//! memory, write nothing and create, move or release no object. They are
//! compiler builtins, not library functions: no provider declares them, and
//! the gateway models the compiler's builtins in its own tables
//! (`__builtin_expect` in `legacy_condition_desugar`, the `__builtin_mem*`
//! writers in `constructed_state`, the type operators in
//! `legacy_return_call::NOT_A_CALLEE`). [`BUILTINS`] is that table for the
//! six bit counts: each name, its operand type, and its one C fault case
//! (zero operand).
//!
//! # The rule
//!
//! Rule 10s (CG01's node table) never calls a node with a C fault case
//! custody-neutral without its obligation discharged. The obligation of a
//! bit count is `x ≠ 0`. [`environment`] discharges it per call site from
//! the function's Clang AST ([`site_facts`], decided by [`decide`]):
//!
//! 1. **The operand** is a read of one named object `x` through parentheses
//!    and integer conversions to an unsigned type of no lower rank
//!    (widening or same-rank sign changes keep a nonzero value nonzero). A
//!    narrowing conversion (`__builtin_ctz((U32)val)` of a 64-bit `val`), an
//!    expression, a member, a subscript or a call refuses
//!    ([`Reason::Operand`]).
//! 2. **The object is stable**: a parameter, or an automatic local with an
//!    initializer, of a non-volatile integer type, whose address no `&`
//!    takes, which no assignment, compound assignment, increment or
//!    decrement writes anywhere in the function, and whose own initializer
//!    does not hold the call; the function holds no `asm` statement. Its
//!    value is then fixed from its declaration on, so a test of `x` that
//!    held on the way to the call still holds at the call
//!    ([`Reason::Unstable`]).
//! 3. **A guard proves `x ≠ 0` on the edge the call is reached by**
//!    ([`proves`]): the call lies in the selected arm of `C ? A : B`, the
//!    right operand of `A && B` / `A || B`, or a branch of `if (C)`, and
//!    `C` proves `x ≠ 0` on that edge; or an earlier statement of an
//!    enclosing block is `if (C) S` whose `S` always returns (or, since the
//!    remainder card, continues or breaks) and whose `C` proves `x ≠ 0` on
//!    its false edge. A condition proves it by `x`,
//!    `x != 0`, `x > 0`, `!(…)` flipping the edge, `&&` on the true edge and
//!    `||` on the false edge (either operand), with `x` read through any
//!    integer conversion (a conversion maps zero to zero). The statement
//!    forms need structured flow: a function with a label, a `goto`, or a
//!    `case`/`default` label inside the guarded region refuses them
//!    ([`Reason::Unguarded`]). `assert(x != 0)` is no guard: under `NDEBUG`
//!    it is `((void)0)`, and otherwise it is a call, not a branch.
//!
//! When every bit-count call site of the function is discharged, and the
//! analysed tokens and the Clang AST agree on the sites (the same callee
//! names on the same lines, the same number of times; [`Reason::Unmatched`]
//! otherwise), the function's CFG is built under an environment that holds
//! [`neutral_contract`] (the parameter `Borrowed`, no result custody) for
//! each bit count it calls: every older route then reads the call as the
//! identity on custody, which it is. Otherwise nothing is added, and every
//! site keeps the base refusal byte for byte (``call to uncontracted
//! function `__builtin_clz` ``, or the position's own refusal text); the
//! reason is recorded on the typed-path parity stream only. A declaration
//! the environment already holds for one of the names is never replaced.
//!
//! Monotone: a function with any undischarged site is analysed exactly as at
//! base. `QCore.BitCountBuiltins` models the builtins with their undefined
//! case, [`proves`], [`decide`] and the vectors [`PROOF_VECTORS`] and
//! [`DECISION_VECTORS`].
//!
//! # The entry premise (card K2-CALLER-NONZERO-PRECONDITION)
//!
//! On the user's decision of 2026-11-28 ("Carry it to callers"), a site that
//! rule 94 refuses only for want of a guard ([`Reason::Unguarded`]) whose
//! operand is the function's own stable formal at parameter index `K` (never
//! written, never address-taken, read through widening conversions only) is
//! admitted under the **entry premise** `bit-count-entry-nonzero:F:K`
//! ([`decide_entry`], [`premise_name`]) when every invocation of `F` is a
//! direct call of this unit ([`closed`]: internal linkage, and every other
//! use of the name a direct call or a file-scope prototype). The premise is
//! carried (`arm_obligations::carry_declaration_premise`, as rule 90's) into
//! every row whose derivation reaches `F`, its own included: such a row is
//! `Safe` only conditioned on the premise, listed among its assumptions,
//! never unconditionally.
//!
//! Every call of `F` (in any function's CFG build, [`caller_tokens`]) must
//! discharge the premise: its actual at `K` must be a site rule 94 admits
//! ([`discharges`]: a stable named object through widening conversions, a
//! guard on the call's path proving it nonzero). A call that does not is
//! refused: its callee spelling becomes `literal_premise::UNMET_PREFIX` +
//! `bit_count_nonzero_<K>__F`, which every reader treats as an undeclared
//! callee, and whose refusal names the premise ([`unmet_description`]).
//! Which functions are premised is read from the callee's AST alone at the
//! call site ([`premised_formals`]: closure-blind, a superset of what
//! [`environment`] admits under), so no build applies a premised callee's
//! contract without the check. A narrowing conversion of the operand (lz4's
//! `(U32)val`) stays refused where it is reached: it does not keep a nonzero
//! value nonzero. The
//! premise is not carried through another formal (a callee that passes its
//! own formal on unguarded is refused at that call).
//! `QCore.BitCountEntryPremise` models the entry decision, the call reading
//! and their composition ([`ENTRY_VECTORS`], [`CALL_VECTORS`]).
//!
//! # The path readings (the K2-BUILTIN-BIT-COUNTS remainder)
//!
//! `bit_count_paths` adds three readings to the guards: an integer constant
//! expression decides its edge at the target ([`Cond::Const`]; a site reached
//! only by an edge no execution takes is admitted whatever its operand,
//! [`refutes`]), `A != B` proves `x = A ^ B` nonzero ([`Cond::Unequal`]), and
//! `continue` / `break` end an early exit as `return` does.
//! `QCore.BitCountBuiltins` models [`Cond::Const`], [`Cond::Unequal`] and
//! [`refutes`] ([`REFUTE_VECTORS`]); `QCore.BitCountPaths` the evaluator, the
//! xor and the exits.

use std::collections::BTreeMap;

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// The rule id.
pub(crate) const RULE: &str = "94";

/// The bit-count builtins: name and operand type (as Clang spells it). Each
/// has one C fault case, a zero operand.
pub(crate) const BUILTINS: [(&str, &str); 6] = [
    ("__builtin_clz", "unsigned int"),
    ("__builtin_ctz", "unsigned int"),
    ("__builtin_clzl", "unsigned long"),
    ("__builtin_ctzl", "unsigned long"),
    ("__builtin_clzll", "unsigned long long"),
    ("__builtin_ctzll", "unsigned long long"),
];

/// Whether `name` is a bit-count builtin of [`BUILTINS`].
pub(crate) fn is_bit_count(name: &str) -> bool {
    BUILTINS.iter().any(|(builtin, _)| *builtin == name)
}

/// The contract a discharged bit count is read with: its one parameter
/// `Borrowed` (a scalar it reads), no result custody, no other clause.
pub(crate) fn neutral_contract() -> ResourceFunctionContract {
    ResourceFunctionContract::new([ResourceParameterMode::Borrowed], ResourceReturnMode::None)
}

/// Why a site is not discharged (each keeps the base refusal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    /// The operand is not a named object read through widening conversions.
    Operand,
    /// The object is not a stable automatic integer object.
    Unstable,
    /// No guard proves the operand nonzero on the edge the call is reached by.
    Unguarded,
    /// The analysed tokens and the Clang AST disagree on the sites.
    Unmatched,
}

impl Reason {
    /// The reason's stable key.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Operand => "bit-count-operand-not-a-named-object",
            Self::Unstable => "bit-count-operand-object-not-stable",
            Self::Unguarded => "bit-count-operand-not-proved-nonzero",
            Self::Unmatched => "bit-count-sites-unmatched",
        }
    }
}

/// An abstract controlling expression, over one object `x`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cond {
    /// `x`, through integer conversions.
    Read,
    /// The integer constant `0`.
    Zero,
    /// `!C`.
    Not(Box<Cond>),
    /// A comparison `A op B`.
    Compare(&'static str, Box<Cond>, Box<Cond>),
    /// `A && B`.
    And(Box<Cond>, Box<Cond>),
    /// `A || B`.
    Or(Box<Cond>, Box<Cond>),
    /// Anything else.
    Other,
    /// An integer constant expression with this truth value at the target
    /// (`bit_count_paths::constant`): its other edge is never taken.
    Const(bool),
    /// `A != B` over the two operands of the object's initializer `A ^ B`
    /// (`bit_count_paths::xor_pair`): true exactly when the object is
    /// nonzero.
    Unequal,
}

/// Whether `cond` evaluating to `edge` (non-zero: `true`) proves `x ≠ 0`.
pub(crate) fn proves(cond: &Cond, edge: bool) -> bool {
    use Cond::{And, Compare, Not, Or, Read, Zero};
    match cond {
        Read => edge,
        Not(inner) => proves(inner, !edge),
        Compare(op, left, right) => {
            let (l, r) = (left.as_ref(), right.as_ref());
            let read_zero = *l == Read && *r == Zero;
            let zero_read = *l == Zero && *r == Read;
            match *op {
                "!=" => edge && (read_zero || zero_read),
                "==" => !edge && (read_zero || zero_read),
                ">" => edge && read_zero,
                "<" => edge && zero_read,
                "<=" => !edge && read_zero,
                ">=" => !edge && zero_read,
                _ => false,
            }
        }
        And(left, right) => edge && (proves(left, true) || proves(right, true)),
        Or(left, right) => !edge && (proves(left, false) || proves(right, false)),
        // A constant never takes its other edge (nothing holds there, so
        // everything does); `A != B` over `x = A ^ B` is `x != 0`.
        Cond::Const(value) => *value != edge,
        Cond::Unequal => edge,
        _ => false,
    }
}

/// Whether `cond` can never evaluate to `edge` (non-zero: `true`): the edge
/// is never taken, so a call reached only by it is unreachable. Shared with
/// `QCore.BitCountBuiltins.refutes`.
pub(crate) fn refutes(cond: &Cond, edge: bool) -> bool {
    use Cond::{And, Const, Not, Or, Zero};
    match cond {
        Const(value) => *value != edge,
        Zero => edge,
        Not(inner) => refutes(inner, !edge),
        And(left, right) if edge => refutes(left, true) || refutes(right, true),
        And(left, right) => refutes(left, false) && refutes(right, false),
        Or(left, right) if edge => refutes(left, true) && refutes(right, true),
        Or(left, right) => refutes(left, false) || refutes(right, false),
        _ => false,
    }
}

/// How the call is reached from a guard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Guard {
    /// Inside an expression: the selected arm of `?:`, or the right operand
    /// of `&&` / `||`; `edge` is the deciding operand's value on that edge.
    Expression { cond: Cond, edge: bool },
    /// Inside a branch of `if (C)`; `edge` is `true` for the then-branch.
    Branch { cond: Cond, edge: bool },
    /// After `if (C) S` in an enclosing block, `S` always returning: the
    /// call is reached on `C`'s false edge only.
    EarlyExit { cond: Cond },
}

/// The facts [`decide`] reads for one site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SiteFacts {
    /// The operand is a named object read through widening conversions.
    pub(crate) named_operand: bool,
    /// The object is stable (rule (2)).
    pub(crate) stable: bool,
    /// The function's flow is structured enough for the statement guards
    /// (no label or `goto`; no `case`/`default` label inside the region).
    pub(crate) structured: bool,
    /// Every guard on the way from the function body to the call.
    pub(crate) guards: Vec<Guard>,
}

/// Rule 94's decision for one site. A site no execution reaches (a guard on
/// its path whose edge is never taken, statement guards on structured flow
/// only) carries no obligation and is admitted whatever its operand.
pub(crate) fn decide(facts: &SiteFacts) -> Result<(), Reason> {
    let unreachable = facts.guards.iter().any(|guard| match guard {
        Guard::Expression { cond, edge } => refutes(cond, *edge),
        Guard::Branch { cond, edge } => facts.structured && refutes(cond, *edge),
        Guard::EarlyExit { cond } => facts.structured && refutes(cond, false),
    });
    if unreachable {
        return Ok(());
    }
    if !facts.named_operand {
        return Err(Reason::Operand);
    }
    if !facts.stable {
        return Err(Reason::Unstable);
    }
    let discharged = facts.guards.iter().any(|guard| match guard {
        Guard::Expression { cond, edge } => proves(cond, *edge),
        Guard::Branch { cond, edge } => facts.structured && proves(cond, *edge),
        Guard::EarlyExit { cond } => facts.structured && proves(cond, false),
    });
    if discharged {
        Ok(())
    } else {
        Err(Reason::Unguarded)
    }
}

/// The decision's code, shared with Lean.
#[cfg(test)]
pub(crate) fn code(decision: Result<(), Reason>) -> &'static str {
    match decision {
        Ok(()) => "admit",
        Err(reason) => reason.key(),
    }
}

// ---- Card K2-CALLER-NONZERO-PRECONDITION: the entry premise ----

/// How a site of a function's own body is admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Admission {
    /// A guard on the path proves the operand nonzero (rule 94 as before).
    Admit,
    /// No guard does, and the operand is the function's unwritten formal at
    /// this parameter index: the function is admitted under the entry
    /// premise that the formal is nonzero, discharged at every call site.
    Premise(usize),
}

/// The decision for a site of a function's own body: rule 94's [`decide`],
/// except that a site refused only for want of a guard, whose operand is the
/// stable formal `formal` of a function whose invocations are all direct
/// calls of this unit (`closed`), is admitted under that formal's premise.
/// Shared with `QCore.BitCountEntryPremise.decideEntry`.
pub(crate) fn decide_entry(
    facts: &SiteFacts,
    formal: Option<usize>,
    closed: bool,
) -> Result<Admission, Reason> {
    match decide(facts) {
        Ok(()) => Ok(Admission::Admit),
        Err(Reason::Unguarded) if closed => formal.map(Admission::Premise).ok_or(Reason::Unguarded),
        Err(reason) => Err(reason),
    }
}

/// The entry decision's code, shared with Lean.
pub(crate) fn entry_code(decision: Result<Admission, Reason>) -> &'static str {
    match decision {
        Ok(Admission::Admit) => "admit",
        Ok(Admission::Premise(_)) => "premise",
        Err(reason) => reason.key(),
    }
}

/// The named premise a function admitted under its formal at `index` carries
/// into every row whose derivation reaches it.
pub(crate) fn premise_name(function: &str, index: usize) -> String {
    format!("bit-count-entry-nonzero:{function}:{index}")
}

/// The callee spelling's mark under `literal_premise::UNMET_PREFIX` for a
/// call that does not discharge a callee's entry premise:
/// `bit_count_nonzero_<index>__<callee>`.
const UNMET_MARK: &str = "bit_count_nonzero_";

/// For a rewritten callee spelling (the part after
/// `literal_premise::UNMET_PREFIX`): the callee and the parameter index of
/// the undischarged premise.
fn unmet_parts(rest: &str) -> Option<(&str, usize)> {
    let rest = rest.strip_prefix(UNMET_MARK)?;
    let (index, callee) = rest.split_once("__")?;
    if index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) || callee.is_empty() {
        return None;
    }
    Some((callee, index.parse().ok()?))
}

/// The callee a rewritten spelling stands for (hook of
/// `literal_premise::unmet_callee`).
pub(crate) fn unmet_callee(rest: &str) -> Option<&str> {
    unmet_parts(rest).map(|(callee, _)| callee)
}

/// The refusal wording of a rewritten spelling (hook of
/// `literal_premise::unmet_description`): it names the premise.
pub(crate) fn unmet_description(rest: &str) -> Option<String> {
    let (callee, index) = unmet_parts(rest)?;
    Some(format!(
        "call to `{callee}` outside its entry premise `{}` (the actual is not proved nonzero)",
        premise_name(callee, index)
    ))
}

/// Shared with `QCore.BitCountEntryPremise.entryVectors`: a site shape of a
/// callee's own body and its entry decision.
#[cfg(test)]
pub(crate) const ENTRY_VECTORS: [(&str, &str); 7] = [
    ("guarded_formal", "admit"),
    ("unguarded_formal", "premise"),
    (
        "unguarded_formal_open",
        "bit-count-operand-not-proved-nonzero",
    ),
    ("unguarded_local", "bit-count-operand-not-proved-nonzero"),
    ("written_formal", "bit-count-operand-object-not-stable"),
    ("narrowed_formal", "bit-count-operand-not-a-named-object"),
    ("guarded_local_open", "admit"),
];

/// The facts, formal and closure each [`ENTRY_VECTORS`] shape stands for.
#[cfg(test)]
pub(crate) fn entry_vector(shape: &str) -> (SiteFacts, Option<usize>, bool) {
    let guarded = vector_facts("branch_guard");
    let unguarded = vector_facts("no_guard");
    match shape {
        "guarded_formal" => (guarded, Some(0), true),
        "unguarded_formal" => (unguarded, Some(0), true),
        "unguarded_formal_open" => (unguarded, Some(0), false),
        "unguarded_local" => (unguarded, None, true),
        "written_formal" => (
            SiteFacts {
                stable: false,
                ..unguarded
            },
            Some(0),
            true,
        ),
        "narrowed_formal" => (
            SiteFacts {
                named_operand: false,
                ..unguarded
            },
            Some(0),
            true,
        ),
        "guarded_local_open" => (guarded, None, false),
        _ => (unguarded, None, false),
    }
}

/// Shared with `QCore.BitCountEntryPremise.callVectors`: a call site's
/// actual (its rule 94 facts) and whether it discharges the premise.
#[cfg(test)]
pub(crate) const CALL_VECTORS: [(&str, &str); 6] = [
    ("ternary_guard", "discharged"),
    ("branch_guard", "discharged"),
    ("early_exit", "discharged"),
    ("no_guard", "undischarged"),
    ("written_object", "undischarged"),
    ("narrowed_operand", "undischarged"),
];

/// Whether an actual with these facts discharges a callee's premise: exactly
/// rule 94's admission of a site with that operand.
pub(crate) fn discharges(facts: &SiteFacts) -> bool {
    decide(facts).is_ok()
}

/// Shared with `QCore.BitCountBuiltins.proofVectors`: a condition shape, an
/// edge, and whether it proves `x ≠ 0`.
#[cfg(test)]
pub(crate) const PROOF_VECTORS: [(&str, bool, bool); 24] = [
    ("x", true, true),
    ("x", false, false),
    ("x != 0", true, true),
    ("0 != x", true, true),
    ("x != 0", false, false),
    ("x == 0", false, true),
    ("x == 0", true, false),
    ("x > 0", true, true),
    ("0 < x", true, true),
    ("x <= 0", false, true),
    ("x >= 0", true, false),
    ("!x", false, true),
    ("!x", true, false),
    ("x && y", true, true),
    ("y && x", true, true),
    ("x && y", false, false),
    ("x == 0 || y", false, true),
    ("y", true, false),
    ("a != b", true, true),
    ("a != b", false, false),
    ("a == b", false, true),
    ("a == b", true, false),
    ("false", true, true),
    ("true", true, false),
];

/// Shared with `QCore.BitCountBuiltins.refuteVectors`: a condition shape, an
/// edge, and whether that edge is never taken.
#[cfg(test)]
pub(crate) const REFUTE_VECTORS: [(&str, bool, bool); 11] = [
    ("true", false, true),
    ("true", true, false),
    ("false", true, true),
    ("0", true, true),
    ("0", false, false),
    ("false && y", true, true),
    ("false && y", false, false),
    ("true || y", false, true),
    ("!false", false, true),
    ("x", true, false),
    ("x", false, false),
];

/// The abstract condition each [`PROOF_VECTORS`] shape stands for.
#[cfg(test)]
pub(crate) fn vector_cond(shape: &str) -> Cond {
    use Cond::{And, Compare, Const, Not, Or, Other, Read, Unequal, Zero};
    let b = Box::new;
    match shape {
        "x" => Read,
        "x != 0" => Compare("!=", b(Read), b(Zero)),
        "0 != x" => Compare("!=", b(Zero), b(Read)),
        "x == 0" => Compare("==", b(Read), b(Zero)),
        "x > 0" => Compare(">", b(Read), b(Zero)),
        "0 < x" => Compare("<", b(Zero), b(Read)),
        "x <= 0" => Compare("<=", b(Read), b(Zero)),
        "x >= 0" => Compare(">=", b(Read), b(Zero)),
        "!x" => Not(b(Read)),
        "x && y" => And(b(Read), b(Other)),
        "y && x" => And(b(Other), b(Read)),
        "x == 0 || y" => Or(b(Compare("==", b(Read), b(Zero))), b(Other)),
        "a != b" => Unequal,
        "a == b" => Not(b(Unequal)),
        "true" => Const(true),
        "false" => Const(false),
        "0" => Zero,
        "false && y" => And(b(Const(false)), b(Other)),
        "true || y" => Or(b(Const(true)), b(Other)),
        "!false" => Not(b(Const(false))),
        _ => Other,
    }
}

/// Shared with `QCore.BitCountBuiltins.decisionVectors`: a site shape and
/// rule 94's answer.
#[cfg(test)]
pub(crate) const DECISION_VECTORS: [(&str, &str); 15] = [
    ("ternary_guard", "admit"),
    ("branch_guard", "admit"),
    ("early_exit", "admit"),
    ("no_guard", "bit-count-operand-not-proved-nonzero"),
    ("wrong_edge", "bit-count-operand-not-proved-nonzero"),
    (
        "branch_unstructured",
        "bit-count-operand-not-proved-nonzero",
    ),
    ("written_object", "bit-count-operand-object-not-stable"),
    ("narrowed_operand", "bit-count-operand-not-a-named-object"),
    ("ternary_unstructured", "admit"),
    ("dead_arm", "admit"),
    (
        "dead_arm_unstructured",
        "bit-count-operand-not-a-named-object",
    ),
    ("dead_expression_arm", "admit"),
    ("dead_after_exit", "admit"),
    ("xor_after_equal_exit", "admit"),
    ("xor_other_pair", "bit-count-operand-not-proved-nonzero"),
];

/// The facts each [`DECISION_VECTORS`] shape stands for.
#[cfg(test)]
pub(crate) fn vector_facts(shape: &str) -> SiteFacts {
    let ne = vector_cond("x != 0");
    let eq = vector_cond("x == 0");
    let mut facts = SiteFacts {
        named_operand: true,
        stable: true,
        structured: true,
        guards: Vec::new(),
    };
    match shape {
        "ternary_guard" => facts.guards.push(Guard::Expression {
            cond: eq,
            edge: false,
        }),
        "branch_guard" => facts.guards.push(Guard::Branch {
            cond: ne,
            edge: true,
        }),
        "early_exit" => facts.guards.push(Guard::EarlyExit { cond: eq }),
        "wrong_edge" => facts.guards.push(Guard::Expression {
            cond: eq,
            edge: true,
        }),
        "branch_unstructured" => {
            facts.structured = false;
            facts.guards.push(Guard::Branch {
                cond: ne,
                edge: true,
            });
        }
        "written_object" => {
            facts.stable = false;
            facts.guards.push(Guard::Branch {
                cond: ne,
                edge: true,
            });
        }
        "narrowed_operand" => {
            facts.named_operand = false;
            facts.guards.push(Guard::Branch {
                cond: ne,
                edge: true,
            });
        }
        "ternary_unstructured" => {
            facts.structured = false;
            facts.guards.push(Guard::Expression {
                cond: ne,
                edge: true,
            });
        }
        "dead_arm" | "dead_arm_unstructured" => {
            facts.named_operand = false;
            facts.structured = shape == "dead_arm";
            facts.guards.push(Guard::Branch {
                cond: vector_cond("true"),
                edge: false,
            });
        }
        "dead_expression_arm" => {
            facts.named_operand = false;
            facts.stable = false;
            facts.structured = false;
            facts.guards.push(Guard::Expression {
                cond: vector_cond("false && y"),
                edge: true,
            });
        }
        "dead_after_exit" => {
            facts.named_operand = false;
            facts.guards.push(Guard::EarlyExit {
                cond: vector_cond("true"),
            });
        }
        "xor_after_equal_exit" => facts.guards.push(Guard::EarlyExit {
            cond: vector_cond("a == b"),
        }),
        "xor_other_pair" => facts.guards.push(Guard::EarlyExit {
            cond: vector_cond("y"),
        }),
        _ => {}
    }
    facts
}

// ---- Reading the Clang AST ----

/// Parentheses carry no evaluation.
fn strip_parens(mut node: &Value) -> &Value {
    while kind(node) == "ParenExpr" {
        match children(node).first() {
            Some(inner) => node = inner,
            None => break,
        }
    }
    node
}

fn qual_type(node: &Value) -> &str {
    node["type"]["desugaredQualType"]
        .as_str()
        .or_else(|| node["type"]["qualType"].as_str())
        .unwrap_or("")
}

/// The integer conversion rank of a type spelling (C11 6.3.1.1), with its
/// signedness; `None` for every other type (`_Bool`, enumerations,
/// pointers, floating, qualified spellings).
fn rank(spelling: &str) -> Option<(u8, bool)> {
    Some(match spelling {
        "char" | "signed char" => (1, false),
        "unsigned char" => (1, true),
        "short" => (2, false),
        "unsigned short" => (2, true),
        "int" => (3, false),
        "unsigned int" => (3, true),
        "long" => (4, false),
        "unsigned long" => (4, true),
        "long long" => (5, false),
        "unsigned long long" => (5, true),
        _ => return None,
    })
}

/// A cast that keeps a nonzero value nonzero into an unsigned type: an
/// integer conversion to an unsigned type of no lower rank (C11 6.3.1.3:
/// the value modulo `2^N`, and every value of the source type is below
/// `2^N` in magnitude), or a no-op.
pub(crate) fn widening(node: &Value) -> bool {
    match node["castKind"].as_str() {
        Some("NoOp") => true,
        Some("IntegralCast") => {
            let Some(inner) = children(node).first() else {
                return false;
            };
            match (rank(qual_type(inner)), rank(qual_type(node))) {
                (Some((from, _)), Some((to, true))) => from <= to,
                _ => false,
            }
        }
        _ => false,
    }
}

/// The declaration a bit count's operand reads, through parentheses and
/// widening conversions: `(decl id, decl kind)`.
fn operand_object(operand: &Value) -> Option<&str> {
    let mut node = strip_parens(operand);
    loop {
        match kind(node) {
            "ImplicitCastExpr" | "CStyleCastExpr"
                if node["castKind"].as_str() == Some("LValueToRValue") =>
            {
                let inner = strip_parens(children(node).first()?);
                return declared_object(inner);
            }
            "ImplicitCastExpr" | "CStyleCastExpr" if widening(node) => {
                node = strip_parens(children(node).first()?);
            }
            _ => return None,
        }
    }
}

/// The id of the variable or parameter a `DeclRefExpr` names.
fn declared_object(node: &Value) -> Option<&str> {
    (kind(node) == "DeclRefExpr"
        && matches!(
            node["referencedDecl"]["kind"].as_str(),
            Some("VarDecl" | "ParmVarDecl")
        ))
    .then(|| node["referencedDecl"]["id"].as_str())
    .flatten()
}

/// Whether `node` reads object `id`, through parentheses and any integer
/// conversion (a conversion maps zero to zero, so `conv(x) ≠ 0 ⇒ x ≠ 0`).
fn reads(node: &Value, id: &str) -> bool {
    let mut node = strip_parens(node);
    loop {
        match kind(node) {
            "ImplicitCastExpr" | "CStyleCastExpr"
                if matches!(
                    node["castKind"].as_str(),
                    Some("LValueToRValue" | "IntegralCast" | "IntegralToBoolean" | "NoOp")
                ) =>
            {
                let Some(inner) = children(node).first() else {
                    return false;
                };
                node = strip_parens(inner);
            }
            _ => return declared_object(node) == Some(id),
        }
    }
}

/// Whether `node` is the integer constant zero.
fn is_zero(node: &Value) -> bool {
    let mut node = strip_parens(node);
    loop {
        match kind(node) {
            "ImplicitCastExpr" | "CStyleCastExpr"
                if node["castKind"].as_str() == Some("IntegralCast") =>
            {
                let Some(inner) = children(node).first() else {
                    return false;
                };
                node = strip_parens(inner);
            }
            "IntegerLiteral" => return node["value"].as_str() == Some("0"),
            _ => return false,
        }
    }
}

/// The abstract condition of a controlling expression over object `id`,
/// with `unequal` reading a comparison of the object's xor
/// operands (`Some(true)` for `!=`, `Some(false)` for `==`), and an integer
/// constant expression read as its value at the target
/// (`bit_count_paths::constant`).
pub(crate) fn read_cond_with(
    node: &Value,
    id: &str,
    unequal: &dyn Fn(&Value) -> Option<bool>,
) -> Cond {
    if reads(node, id) {
        return Cond::Read;
    }
    if is_zero(node) {
        return Cond::Zero;
    }
    if let Some(different) = unequal(node) {
        return if different {
            Cond::Unequal
        } else {
            Cond::Not(Box::new(Cond::Unequal))
        };
    }
    if let Some(value) = crate::bit_count_paths::constant(node) {
        return Cond::Const(value);
    }
    let read_cond = |node: &Value, id: &str| read_cond_with(node, id, unequal);
    let node = strip_parens(node);
    let parts = children(node);
    match (kind(node), node["opcode"].as_str(), parts) {
        ("UnaryOperator", Some("!"), [inner]) => Cond::Not(Box::new(read_cond(inner, id))),
        ("BinaryOperator", Some("&&"), [left, right]) => Cond::And(
            Box::new(read_cond(left, id)),
            Box::new(read_cond(right, id)),
        ),
        ("BinaryOperator", Some("||"), [left, right]) => Cond::Or(
            Box::new(read_cond(left, id)),
            Box::new(read_cond(right, id)),
        ),
        ("BinaryOperator", Some(op), [left, right]) => {
            let op = match op {
                "!=" => "!=",
                "==" => "==",
                ">" => ">",
                "<" => "<",
                "<=" => "<=",
                ">=" => ">=",
                _ => return Cond::Other,
            };
            Cond::Compare(
                op,
                Box::new(read_cond(left, id)),
                Box::new(read_cond(right, id)),
            )
        }
        // An implicit conversion of a whole comparison (`int` to `_Bool`).
        ("ImplicitCastExpr", Some(_) | None, [inner])
            if node["castKind"].as_str() == Some("IntegralToBoolean") =>
        {
            read_cond(inner, id)
        }
        _ => Cond::Other,
    }
}

/// Whether a subtree holds a node of one of `kinds`.
pub(crate) fn holds(node: &Value, kinds: &[&str]) -> bool {
    kinds.contains(&kind(node)) || children(node).iter().any(|child| holds(child, kinds))
}

const LABELS: [&str; 2] = ["CaseStmt", "DefaultStmt"];

/// The `if` statement's operands, when it has no init statement and no
/// condition variable: `(condition, then, else)`.
fn if_parts(node: &Value) -> Option<(&Value, &Value, Option<&Value>)> {
    if node["hasInit"].as_bool() == Some(true) || node["hasVar"].as_bool() == Some(true) {
        return None;
    }
    match children(node) {
        [cond, then] => Some((cond, then, None)),
        [cond, then, otherwise] => Some((cond, then, Some(otherwise))),
        _ => None,
    }
}

/// The object's xor pair (`bit_count_paths::xor_pair`) and what reading it
/// needs: the function and the call.
struct PairContext<'p, 'a> {
    function: &'p Value,
    call: &'p Value,
    pair: &'p crate::bit_count_paths::XorPair<'a>,
}

impl PairContext<'_, '_> {
    /// The comparison reader for a guard whose condition is `cond`: a pair of
    /// stable objects on any guard; a load pair only on a statement guard
    /// whose edge executes `region` first, with nothing in `cond` that can
    /// store (`region` `None`: an expression guard).
    fn reader<'r>(
        &'r self,
        cond: &Value,
        region: Option<&Value>,
    ) -> Option<impl Fn(&Value) -> Option<bool> + 'r> {
        if self.pair.loads()
            && !region.is_some_and(|region| {
                !crate::bit_count_paths::may_store(cond)
                    && crate::bit_count_paths::begins_with(region, self.pair.declaration)
            })
        {
            return None;
        }
        Some(move |node: &Value| {
            crate::bit_count_paths::compares(self.function, node, self.call, self.pair)
        })
    }
}

/// The guards on the path `ancestors` (outermost first, each with the index
/// of the child the path takes), and whether a `case`/`default` label lies
/// inside a statement guard's region.
fn guards(
    ancestors: &[(&Value, usize)],
    id: &str,
    pair: Option<&PairContext<'_, '_>>,
) -> (Vec<Guard>, bool) {
    let read_cond = |cond: &Value, region: Option<&Value>| match pair
        .and_then(|pair| pair.reader(cond, region))
    {
        Some(unequal) => read_cond_with(cond, id, &unequal),
        None => read_cond_with(cond, id, &|_| None),
    };
    let mut found = Vec::new();
    let mut labelled = false;
    for &(node, index) in ancestors {
        let parts = children(node);
        match (kind(node), node["opcode"].as_str()) {
            ("ConditionalOperator", _) if parts.len() == 3 && index > 0 => {
                found.push(Guard::Expression {
                    cond: read_cond(&parts[0], None),
                    edge: index == 1,
                });
            }
            ("BinaryOperator", Some(op @ ("&&" | "||"))) if parts.len() == 2 && index == 1 => {
                found.push(Guard::Expression {
                    cond: read_cond(&parts[0], None),
                    edge: op == "&&",
                });
            }
            ("IfStmt", _) => {
                if let Some((cond, then, otherwise)) = if_parts(node) {
                    let branch = match index {
                        1 => Some((then, true)),
                        2 => otherwise.map(|otherwise| (otherwise, false)),
                        _ => None,
                    };
                    if let Some((region, edge)) = branch {
                        labelled |= holds(region, &LABELS);
                        found.push(Guard::Branch {
                            cond: read_cond(cond, Some(region)),
                            edge,
                        });
                    }
                }
            }
            ("CompoundStmt", _) => {
                for (at, sibling) in parts.iter().enumerate().take(index) {
                    if kind(sibling) != "IfStmt" {
                        continue;
                    }
                    let Some((cond, then, _)) = if_parts(sibling) else {
                        continue;
                    };
                    // K2-BUILTIN-BIT-COUNTS remainder: `continue` and
                    // `break` leave the block as `return` does.
                    if !crate::bit_count_paths::always_exits(then) {
                        continue;
                    }
                    labelled |= parts[at + 1..=index]
                        .iter()
                        .any(|later| holds(later, &LABELS));
                    found.push(Guard::EarlyExit {
                        cond: read_cond(cond, Some(&parts[at + 1])),
                    });
                }
            }
            _ => {}
        }
    }
    (found, labelled)
}

/// Whether object `id` is stable in `function` (rule (2)), the call at
/// `call` not inside its own initializer.
pub(crate) fn stable(function: &Value, id: &str, call: &Value) -> bool {
    let Some(declaration) = find_declaration(function, id) else {
        return false;
    };
    // A `const` object is the more stable; `volatile` or any other spelling
    // (an enumeration, `_Bool`, a pointer) is refused.
    let spelling = qual_type(declaration);
    let spelling = spelling.strip_prefix("const ").unwrap_or(spelling);
    if rank(spelling).is_none()
        || declaration["type"]["qualType"]
            .as_str()
            .is_some_and(|q| q.contains("volatile"))
    {
        return false;
    }
    match kind(declaration) {
        "ParmVarDecl" => {}
        "VarDecl" => {
            if declaration["storageClass"].is_string()
                || declaration["init"].as_str().is_none()
                || contains(declaration, call)
            {
                return false;
            }
        }
        _ => return false,
    }
    !holds(function, &["GCCAsmStmt", "MSAsmStmt"]) && !written(function, id)
}

/// The declaration with this id inside `function` (a parameter or a local).
pub(crate) fn find_declaration<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if matches!(kind(node), "ParmVarDecl" | "VarDecl") && node["id"].as_str() == Some(id) {
        return Some(node);
    }
    children(node)
        .iter()
        .find_map(|child| find_declaration(child, id))
}

pub(crate) fn contains(node: &Value, target: &Value) -> bool {
    std::ptr::eq(node, target) || children(node).iter().any(|child| contains(child, target))
}

/// Whether any `&`, assignment, compound assignment, increment or decrement
/// in `node` has object `id` as its operand or destination.
pub(crate) fn written(node: &Value, id: &str) -> bool {
    let parts = children(node);
    let names = |operand: &Value| declared_object(strip_parens(operand)) == Some(id);
    let writes = match (kind(node), node["opcode"].as_str()) {
        ("UnaryOperator", Some("&" | "++" | "--")) => parts.first().is_some_and(names),
        ("BinaryOperator", Some("=")) | ("CompoundAssignOperator", _) => {
            parts.first().is_some_and(names)
        }
        _ => false,
    };
    writes || parts.iter().any(|child| written(child, id))
}

/// One bit-count call of a function body, with its callee, its facts and
/// the parameter index of its operand when that is a formal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Site {
    pub(crate) callee: String,
    pub(crate) line: usize,
    pub(crate) formal: Option<usize>,
    pub(crate) facts: SiteFacts,
}

impl Site {
    /// Rule 94's decision.
    pub(crate) fn decision(&self) -> Result<(), Reason> {
        decide(&self.facts)
    }

    /// The entry decision, for a function whose invocations are `closed`.
    pub(crate) fn entry(&self, closed: bool) -> Result<Admission, Reason> {
        decide_entry(&self.facts, self.formal, closed)
    }
}

/// The callee of a bit-count call: its builtin decay names a table row.
fn bit_count_callee(call: &Value) -> Option<&str> {
    let callee = strip_parens(children(call).first()?);
    if kind(callee) != "ImplicitCastExpr" || callee["castKind"].as_str() != Some("BuiltinFnToFnPtr")
    {
        return None;
    }
    let reference = strip_parens(children(callee).first()?);
    let name = (kind(reference) == "DeclRefExpr"
        && reference["referencedDecl"]["kind"].as_str() == Some("FunctionDecl"))
    .then(|| reference["referencedDecl"]["name"].as_str())
    .flatten()?;
    is_bit_count(name).then_some(name)
}

/// The facts of one call's `operand` (a bit count's one argument, or the
/// actual a caller passes at a premised formal), its ancestors given
/// (outermost first), with the operand object's id.
pub(crate) fn operand_facts<'a>(
    function: &'a Value,
    call: &Value,
    operand: Option<&'a Value>,
    ancestors: &[(&Value, usize)],
    structured: bool,
) -> (SiteFacts, Option<&'a str>) {
    // The guards are read for every operand: a site no execution reaches is
    // admitted whatever its operand (the remainder's constant edges). An
    // operand that is no named object reads no condition but a constant.
    let id = operand.and_then(operand_object);
    let pair = id.and_then(|id| crate::bit_count_paths::xor_pair(function, id, call));
    let context = pair.as_ref().map(|pair| PairContext {
        function,
        call,
        pair,
    });
    let (guards, labelled) = guards(ancestors, id.unwrap_or(""), context.as_ref());
    (
        SiteFacts {
            named_operand: id.is_some(),
            stable: id.is_some_and(|id| stable(function, id, call)),
            structured: structured && !labelled,
            guards,
        },
        id,
    )
}

/// The parameter index of the formal `id` of `function`, if it is one.
fn formal_index(function: &Value, id: &str) -> Option<usize> {
    children(function)
        .iter()
        .filter(|node| kind(node) == "ParmVarDecl")
        .position(|node| node["id"].as_str() == Some(id))
}

/// Whether a function body has no label or `goto` (the statement guards'
/// structured flow).
fn structured_flow(function: &Value) -> bool {
    !holds(function, &["LabelStmt", "GotoStmt", "IndirectGotoStmt"])
}

/// Every bit-count call of `function` (its `FunctionDecl`), with its line.
pub(crate) fn sites(function: &Value, line: &dyn Fn(&Value) -> Option<usize>) -> Vec<Site> {
    let structured = structured_flow(function);
    let mut out = Vec::new();
    let mut path = Vec::new();
    walk(function, function, &mut path, structured, line, &mut out);
    out
}

fn walk<'a>(
    function: &'a Value,
    node: &'a Value,
    path: &mut Vec<(&'a Value, usize)>,
    structured: bool,
    line: &dyn Fn(&Value) -> Option<usize>,
    out: &mut Vec<Site>,
) {
    if kind(node) == "CallExpr"
        && let Some(callee) = bit_count_callee(node)
    {
        let operand = match children(node) {
            [_, operand] => Some(operand),
            _ => None,
        };
        let (facts, id) = operand_facts(function, node, operand, path, structured);
        out.push(Site {
            callee: callee.to_owned(),
            line: line(node).unwrap_or(0),
            formal: id.and_then(|id| formal_index(function, id)),
            facts,
        });
    }
    for (index, child) in children(node).iter().enumerate() {
        path.push((node, index));
        walk(function, child, path, structured, line, out);
        path.pop();
    }
}

/// Whether every invocation of `function` in the unit is a direct call of
/// this token stream: the definition has internal linkage, and every other
/// occurrence of its identifier is a direct call (`function (` in a call
/// position, never after `.`, `->` or `&`) or a file-scope prototype
/// (`function ( … ) ;` at brace depth zero). Any other use (its address
/// taken, a designator, a parenthesised name, a block-scope declarator)
/// refuses, so no indirect call can reach the body.
pub(crate) fn closed(tokens: &[crate::legacy_c::Token], function: &str) -> bool {
    closed_inner(tokens, function).unwrap_or(false)
}

fn closed_inner(tokens: &[crate::legacy_c::Token], function: &str) -> Option<bool> {
    if !crate::legacy_c::callee_scope::has_internal_linkage(tokens, function) {
        return Some(false);
    }
    let (body_start, _) = crate::legacy_c::find_function_body(tokens, function)?;
    let close = body_start.checked_sub(1)?;
    if tokens[close].text != ")" {
        return Some(false);
    }
    // The definition's own name: the identifier before its parameter list.
    let mut depth = 0usize;
    let mut open = None;
    for index in (0..=close).rev() {
        match tokens[index].text.as_str() {
            ")" => depth += 1,
            "(" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    open = Some(index);
                    break;
                }
            }
            _ => {}
        }
    }
    let definition = open?.checked_sub(1)?;
    if tokens[definition].text != function {
        return Some(false);
    }
    let mut braces = 0usize;
    for (index, token) in tokens.iter().enumerate() {
        match token.text.as_str() {
            "{" => braces += 1,
            "}" => braces = braces.checked_sub(1)?,
            _ => {}
        }
        if token.text != function || index == definition {
            continue;
        }
        if tokens.get(index + 1).map(|next| next.text.as_str()) != Some("(") {
            return Some(false);
        }
        let previous = index.checked_sub(1).map(|i| tokens[i].text.as_str());
        let declarator = match previous {
            None => true,
            Some("." | "->" | "&") => return Some(false),
            Some("return" | "else" | "do" | "case") => false,
            Some(word) => word == "*" || is_identifier(word),
        };
        if declarator {
            let end = crate::legacy_c::matching(tokens, index + 1, "(", ")")?;
            if braces != 0 || tokens.get(end + 1).map(|t| t.text.as_str()) != Some(";") {
                return Some(false);
            }
        }
    }
    Some(true)
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

/// Whether the token sites and the AST sites agree: the same multiset of
/// `(line, callee)`.
pub(crate) fn matched(token_sites: &[(usize, String)], sites: &[Site]) -> bool {
    let mut count = BTreeMap::<(usize, &str), i64>::new();
    for (line, callee) in token_sites {
        *count.entry((*line, callee.as_str())).or_default() += 1;
    }
    for site in sites {
        *count.entry((site.line, site.callee.as_str())).or_default() -= 1;
    }
    count.values().all(|value| *value == 0)
}

/// What rule 94 changes in one CFG build of `function`: the token stream
/// (its calls that do not discharge a callee's entry premise rewritten to an
/// unmet-premise callee) and the environment (the neutral contract under each
/// bit count its own body calls). `None` in either is the build's input.
#[derive(Default)]
pub(crate) struct Reading {
    pub(crate) tokens: Option<Vec<crate::legacy_c::Token>>,
    pub(crate) contracts: Option<ResourceContracts>,
}

/// Rule 94's reading of one CFG build of `function`: [`environment`] for its
/// own bit-count sites, and [`caller_tokens`] for its calls of functions
/// admitted under an entry premise.
pub(crate) fn reading(
    tokens: &[crate::legacy_c::Token],
    function: &str,
    contracts: &ResourceContracts,
) -> Reading {
    Reading {
        tokens: caller_tokens(tokens, function, contracts),
        contracts: environment(tokens, function, contracts),
    }
}

/// Rule 94's environment for building `function`'s CFG: the analysed
/// environment with [`neutral_contract`] under each bit count the body calls,
/// when every site is admitted ([`Admission::Admit`], or
/// [`Admission::Premise`] for a function whose invocations are all direct
/// calls of this unit, [`closed`]) and the sites match; `None` (the base
/// environment) otherwise, and for every body that calls none. A function
/// admitted under a premise carries each premise ([`premise_name`]) into
/// every row whose derivation reaches it, its own included.
pub(crate) fn environment(
    tokens: &[crate::legacy_c::Token],
    function: &str,
    contracts: &ResourceContracts,
) -> Option<ResourceContracts> {
    let (open, _) = crate::legacy_c::find_function_body(tokens, function)?;
    let close = crate::legacy_c::matching(tokens, open, "{", "}")?;
    let token_sites = tokens[open..close]
        .windows(2)
        .filter(|pair| is_bit_count(&pair[0].text) && pair[1].text == "(")
        .map(|pair| (pair[0].line, pair[0].text.clone()))
        .collect::<Vec<_>>();
    if token_sites.is_empty() {
        return None;
    }
    if token_sites.iter().any(|(_, name)| {
        contracts.functions().contains_key(name) || contracts.relational().contains_key(name)
    }) {
        return None;
    }
    let sites = crate::typed_access_path::with_indirect_call_unit(|unit| {
        unit.function(function)
            .map(|ast| sites(ast, &|node| unit.node_line(node)))
    })
    .flatten();
    // The closure is read only when a site would need a premise.
    let needs_premise = sites.as_ref().is_some_and(|sites| {
        sites
            .iter()
            .any(|site| site.formal.is_some() && site.decision() == Err(Reason::Unguarded))
    });
    let closed = needs_premise && closed(tokens, function);
    let decisions = sites.as_ref().map(|sites| {
        sites
            .iter()
            .map(|site| site.entry(closed))
            .collect::<Vec<_>>()
    });
    let admitted = match (&sites, &decisions) {
        (Some(sites), Some(decisions)) if matched(&token_sites, sites) => {
            decisions.iter().all(Result::is_ok)
        }
        _ => false,
    };
    record(
        function,
        &token_sites,
        sites.as_deref(),
        decisions.as_deref(),
        admitted,
    );
    if !admitted {
        return None;
    }
    let premises = decisions
        .unwrap_or_default()
        .into_iter()
        .filter_map(|decision| match decision {
            Ok(Admission::Premise(index)) => Some(index),
            _ => None,
        })
        .collect::<std::collections::BTreeSet<_>>();
    for index in premises {
        // Carried into the open unit frame (as rule 90's premise is); a
        // build with no frame open publishes no row.
        let _ = crate::arm_obligations::carry_declaration_premise(
            function,
            RULE,
            &premise_name(function, index),
        );
    }
    let mut environment = contracts.clone();
    for (_, name) in &token_sites {
        environment.insert_contract(name.clone(), neutral_contract());
    }
    Some(environment)
}

/// The premised parameter indices of a function body, read from its AST
/// alone: every bit-count site refused only for want of a guard whose
/// operand is a stable formal. Closure-blind and blind to the body's other
/// sites, so it is a superset of what [`environment`] admits under.
fn premised_formals(function: &Value) -> std::collections::BTreeSet<usize> {
    if !holds_bit_count(function) {
        return std::collections::BTreeSet::new();
    }
    sites(function, &|_| None)
        .into_iter()
        .filter(|site| site.decision() == Err(Reason::Unguarded))
        .filter_map(|site| site.formal)
        .collect()
}

fn holds_bit_count(node: &Value) -> bool {
    (kind(node) == "CallExpr" && bit_count_callee(node).is_some())
        || children(node).iter().any(holds_bit_count)
}

/// The callee of a direct call: a function designator decayed to a pointer.
fn direct_callee(call: &Value) -> Option<&str> {
    let callee = strip_parens(children(call).first()?);
    if kind(callee) != "ImplicitCastExpr"
        || callee["castKind"].as_str() != Some("FunctionToPointerDecay")
    {
        return None;
    }
    let reference = strip_parens(children(callee).first()?);
    (kind(reference) == "DeclRefExpr"
        && reference["referencedDecl"]["kind"].as_str() == Some("FunctionDecl"))
    .then(|| reference["referencedDecl"]["name"].as_str())
    .flatten()
}

/// One direct call of `function`'s body to a premised callee.
struct PremisedCall {
    callee: String,
    line: usize,
    /// The first premised index the actual does not discharge.
    undischarged: Option<usize>,
}

fn premised_calls<'a>(
    function: &'a Value,
    node: &'a Value,
    path: &mut Vec<(&'a Value, usize)>,
    structured: bool,
    premised: &dyn Fn(&str) -> Option<std::collections::BTreeSet<usize>>,
    line: &dyn Fn(&Value) -> Option<usize>,
    out: &mut Vec<PremisedCall>,
) {
    if kind(node) == "CallExpr"
        && let Some(callee) = direct_callee(node)
        && let Some(indices) = premised(callee)
    {
        let undischarged = indices.into_iter().find(|index| {
            let actual = children(node).get(index + 1);
            !discharges(&operand_facts(function, node, actual, path, structured).0)
        });
        out.push(PremisedCall {
            callee: callee.to_owned(),
            line: line(node).unwrap_or(0),
            undischarged,
        });
    }
    for (index, child) in children(node).iter().enumerate() {
        path.push((node, index));
        premised_calls(function, child, path, structured, premised, line, out);
        path.pop();
    }
}

/// The token stream for building `function`'s CFG with every call that does
/// not discharge a callee's entry premise refused: the callee spelling at
/// such a call becomes `literal_premise::UNMET_PREFIX` +
/// `bit_count_nonzero_<index>__<callee>`, which every reader treats as a call
/// to an undeclared callee and whose refusal names the premise. A call
/// discharges the premise at a formal when its actual there is a site rule 94
/// admits ([`discharges`]: a stable named object through widening
/// conversions, with a guard on the path proving it nonzero). Only callees
/// with a contract in force are read (a callee without one is refused at
/// every call already). The AST and the tokens are matched by line: a line
/// whose token calls of a callee and AST calls of it differ in number is
/// refused whole, as is every call when the body's AST is not read. `None`
/// when nothing is rewritten.
pub(crate) fn caller_tokens(
    tokens: &[crate::legacy_c::Token],
    function: &str,
    contracts: &ResourceContracts,
) -> Option<Vec<crate::legacy_c::Token>> {
    let (open, _) = crate::legacy_c::find_function_body(tokens, function)?;
    let close = crate::legacy_c::matching(tokens, open, "{", "}")?;
    // Candidate callees: names the body calls (token level).
    let called = tokens[open..close]
        .windows(2)
        .filter(|pair| pair[1].text == "(" && is_identifier(&pair[0].text))
        .map(|pair| pair[0].text.as_str())
        .filter(|name| !is_bit_count(name))
        .collect::<std::collections::BTreeSet<_>>();
    if called.is_empty() {
        return None;
    }
    let (premised, calls) = crate::typed_access_path::with_indirect_call_unit(|unit| {
        let premised = called
            .iter()
            .filter_map(|name| {
                let formals = premised_formals(unit.function(name)?);
                (!formals.is_empty()).then(|| ((*name).to_owned(), formals))
            })
            .collect::<BTreeMap<_, _>>();
        if premised.is_empty() {
            return (premised, Some(Vec::new()));
        }
        let calls = unit.function(function).map(|ast| {
            let mut out = Vec::new();
            premised_calls(
                ast,
                ast,
                &mut Vec::new(),
                structured_flow(ast),
                &|callee| premised.get(callee).cloned(),
                &|node| unit.node_line(node),
                &mut out,
            );
            out
        });
        (premised, calls)
    })?;
    // Only callees with a contract in force can be applied at a call.
    let premised = premised
        .into_iter()
        .filter(|(name, _)| {
            contracts.functions().contains_key(name) || contracts.relational().contains_key(name)
        })
        .collect::<BTreeMap<_, _>>();
    if premised.is_empty() {
        return None;
    }
    // Per (line, callee): the AST calls, and the first undischarged index.
    let mut ast_count = BTreeMap::<(usize, &str), usize>::new();
    let mut refused = BTreeMap::<(usize, &str), usize>::new();
    for call in calls.iter().flatten() {
        if !premised.contains_key(&call.callee) {
            continue;
        }
        *ast_count
            .entry((call.line, call.callee.as_str()))
            .or_default() += 1;
        if let Some(index) = call.undischarged {
            refused
                .entry((call.line, call.callee.as_str()))
                .or_insert(index);
        }
    }
    let mut token_count = BTreeMap::<(usize, &str), usize>::new();
    for pair in tokens[open..close].windows(2) {
        if pair[1].text == "(" && premised.contains_key(&pair[0].text) {
            *token_count
                .entry((pair[0].line, pair[0].text.as_str()))
                .or_default() += 1;
        }
    }
    let mut rewritten: Option<Vec<crate::legacy_c::Token>> = None;
    for index in open..close {
        let (text, line) = (&tokens[index].text, tokens[index].line);
        let Some(formals) = premised.get(text) else {
            continue;
        };
        if tokens.get(index + 1).map(|next| next.text.as_str()) != Some("(") {
            continue;
        }
        let key = (line, text.as_str());
        let unmatched = calls.is_none() || ast_count.get(&key) != token_count.get(&key);
        let premise = match refused.get(&key) {
            Some(premise) => *premise,
            None if unmatched => formals.iter().next().copied().unwrap_or(0),
            None => continue,
        };
        record_call(function, line, text, premise);
        let target = rewritten.get_or_insert_with(|| tokens.to_vec());
        target[index].text = format!(
            "{}{UNMET_MARK}{premise}__{text}",
            crate::legacy_c::literal_premise::UNMET_PREFIX
        );
    }
    rewritten
}

/// The typed-path parity stream's row for a refused call (evidence only).
fn record_call(function: &str, line: usize, callee: &str, index: usize) {
    if !crate::typed_access_path::parity_enabled() {
        return;
    }
    crate::typed_access_path::record_row(serde_json::json!({
        "function": function,
        "line": line,
        "position": "bit-count-entry-premise",
        "rule": RULE,
        "callee": callee,
        "premise": premise_name(callee, index),
        "site": "bit-count-entry-premise-undischarged",
    }));
}

/// The typed-path parity stream's row for each site (evidence only).
fn record(
    function: &str,
    token_sites: &[(usize, String)],
    sites: Option<&[Site]>,
    decisions: Option<&[Result<Admission, Reason>]>,
    admitted: bool,
) {
    if !crate::typed_access_path::parity_enabled() {
        return;
    }
    let unmatched = match sites {
        Some(sites) => !matched(token_sites, sites),
        None => true,
    };
    for (line, callee) in token_sites {
        let decision = if unmatched {
            Err(Reason::Unmatched)
        } else {
            let found = sites
                .unwrap_or_default()
                .iter()
                .zip(decisions.unwrap_or_default())
                .filter(|(site, _)| site.line == *line && site.callee == *callee)
                .map(|(_, decision)| *decision)
                .collect::<Vec<_>>();
            found
                .iter()
                .find(|decision| decision.is_err())
                .or_else(|| {
                    found
                        .iter()
                        .find(|decision| decision.is_ok_and(|a| a != Admission::Admit))
                })
                .copied()
                .unwrap_or(Ok(Admission::Admit))
        };
        crate::typed_access_path::record_row(serde_json::json!({
            "function": function,
            "line": line,
            "position": "bit-count-builtin",
            "rule": RULE,
            "callee": callee,
            "site": entry_code(decision),
            "function_admitted": admitted,
        }));
    }
}
