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

//! Card **R135-4** (gateway rule 120): two narrow, fail-closed admissions for
//! target-free `Derived(Borrowed)` null-deref premises and read-only
//! string-literal formal fallbacks.
//!
//! 1. **Target-free `Derived(Borrowed)` null-deref premise (rule 120a).**
//!    Extends rule 14n's `premised` check from `Derivation::Identity` alone to
//!    `Derivation::Identity | Derivation::Derived { extent: Borrowed, .. }`,
//!    keeping every other condition unchanged (`targets_empty && unknown &&
//!    may_be_null && !widened && !null_on_path`). The dereference records the
//!    named `null-deref:<fn>:<line>:<var>` premise just as rule 14n does,
//!    while `state.pointers` stays untouched so the binding remains
//!    `may_be_null = true` and `Derived(Borrowed)` for every custody rule.
//!    Tracked, `Mixed`, `Exact`, `Interior`, known, widened, and rule-83
//!    null-joined bindings are never premised.
//! 2. **Read-only string-literal formal fallback (rule 120b).**
//!    Extends rule 62's `Alias` admission for `source == "__qcore_literal__"`
//!    to an unbound single-level object-pointer formal parameter whose every
//!    reference in the function is read-only (`NullTest`, `Dereference`, or a
//!    plain `=` whose RHS is a `StringLiteral`), never passed as a call
//!    argument, returned, address-taken, written (`++`/`--`/compound), copied
//!    into another variable, or stored, and only when the formal is unbound on
//!    the incoming abstract state (`!state.pointers.contains_key(destination)`).
//!    Any bound/tracked destination (including a live tracked pointer
//!    overwritten by a literal or a W4-bound formal) stays on the existing
//!    path.
//!
//! Lean parity: `proof/QCore/DerivedNullPremiseAndLiteralFallback.lean`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::custody_free_copy::{Decision, Use, Visit, classify, single_level_pointer, type_of};
use crate::typed_c_ast::{children, kind};

/// The derivation classes rule 120 distinguishes for the rule-14n null-deref
/// premise (`QCore.DerivedNullPremiseAndLiteralFallback.DerivationClass`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PremisedDerivation {
    Identity,
    DerivedBorrowed,
    DerivedExact,
    DerivedInterior,
    Mixed,
}

impl PremisedDerivation {
    /// Only `Identity` (rule 14n) and `Derived(Borrowed)` (rule 120a) may be
    /// premised at a scalar dereference.
    #[must_use]
    pub const fn is_admitted(self) -> bool {
        matches!(self, Self::Identity | Self::DerivedBorrowed)
    }

    #[cfg(test)]
    pub(crate) const fn lean_name(self) -> &'static str {
        match self {
            Self::Identity => "identity",
            Self::DerivedBorrowed => "derivedBorrowed",
            Self::DerivedExact => "derivedExact",
            Self::DerivedInterior => "derivedInterior",
            Self::Mixed => "mixed",
        }
    }
}

/// Rule 120a's extended null-deref premise predicate
/// (`QCore.DerivedNullPremiseAndLiteralFallback.premised`).
#[must_use]
pub const fn premised_shape(
    targets_empty: bool,
    unknown: bool,
    may_be_null: bool,
    derivation: PremisedDerivation,
    widened: bool,
    null_on_path: bool,
) -> bool {
    targets_empty && unknown && may_be_null && derivation.is_admitted() && !widened && !null_on_path
}

/// How one reference to a formal parameter is used for rule 120b's
/// string-literal fallback decision
/// (`QCore.DerivedNullPremiseAndLiteralFallback.FallbackUse`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiteralFallbackUse {
    LiteralRebind,
    NonLiteralRebind,
    NullTest,
    Dereference,
    CallArgument,
    CopyToLocal,
    InitLocal,
    Return,
    Write,
    Address,
    Other,
}

impl LiteralFallbackUse {
    #[cfg(test)]
    pub(crate) const fn lean_name(self) -> &'static str {
        match self {
            Self::LiteralRebind => "literalRebind",
            Self::NonLiteralRebind => "nonLiteralRebind",
            Self::NullTest => "nullTest",
            Self::Dereference => "dereference",
            Self::CallArgument => "callArgument",
            Self::CopyToLocal => "copyToLocal",
            Self::InitLocal => "initLocal",
            Self::Return => "return",
            Self::Write => "write",
            Self::Address => "address",
            Self::Other => "other",
        }
    }
}

/// Decision table for one reference to a formal candidate under rule 120b
/// (`QCore.DerivedNullPremiseAndLiteralFallback.decideFallbackUse`).
#[must_use]
pub(crate) const fn decide_literal_fallback(used: LiteralFallbackUse) -> Decision {
    match used {
        LiteralFallbackUse::LiteralRebind
        | LiteralFallbackUse::NullTest
        | LiteralFallbackUse::Dereference => Decision::Admit,
        LiteralFallbackUse::NonLiteralRebind
        | LiteralFallbackUse::CallArgument
        | LiteralFallbackUse::CopyToLocal
        | LiteralFallbackUse::InitLocal
        | LiteralFallbackUse::Return
        | LiteralFallbackUse::Write
        | LiteralFallbackUse::Address
        | LiteralFallbackUse::Other => Decision::Withhold,
    }
}

/// Whether a Clang AST expression is a string literal through transparent
/// parentheses and pointer-preserving/decay casts.
pub(crate) fn is_string_literal_expr(mut node: &Value) -> bool {
    loop {
        match kind(node) {
            "StringLiteral" => return true,
            "ParenExpr" => {
                let Some(inner) = children(node).first() else {
                    return false;
                };
                node = inner;
            }
            "ImplicitCastExpr" | "CStyleCastExpr"
                if matches!(
                    node["castKind"].as_str(),
                    Some("ArrayToPointerDecay" | "NoOp" | "BitCast")
                ) =>
            {
                let Some(inner) = children(node).first() else {
                    return false;
                };
                node = inner;
            }
            _ => return false,
        }
    }
}

fn classify_fallback_use(
    visit: &Visit<'_>,
    copies_into: &dyn Fn(&Value) -> Option<String>,
) -> LiteralFallbackUse {
    let (used, _) = classify(visit, copies_into);
    match used {
        Use::Rebind => {
            let is_literal_rhs = visit
                .ancestors
                .last()
                .copied()
                .and_then(|parent| children(parent).get(1))
                .is_some_and(is_string_literal_expr);
            if is_literal_rhs {
                LiteralFallbackUse::LiteralRebind
            } else {
                LiteralFallbackUse::NonLiteralRebind
            }
        }
        Use::NullTest => LiteralFallbackUse::NullTest,
        Use::Dereference => LiteralFallbackUse::Dereference,
        Use::CallArgument => LiteralFallbackUse::CallArgument,
        Use::CopyToLocal => LiteralFallbackUse::CopyToLocal,
        Use::InitLocal => LiteralFallbackUse::InitLocal,
        Use::Return => LiteralFallbackUse::Return,
        Use::Write => LiteralFallbackUse::Write,
        Use::Address => LiteralFallbackUse::Address,
        Use::Other => LiteralFallbackUse::Other,
    }
}

/// Collect the single-level object-pointer formal parameters of a function
/// that receive a string-literal fallback (`p = "literal";`) and whose every
/// reference in the function is read-only.
pub(crate) fn read_literal_fallback_formals<'a>(
    literals: bool,
    visits: &[Visit<'a>],
    parameters: &BTreeMap<&'a str, Vec<&'a Value>>,
    variables: &BTreeMap<&'a str, Vec<&'a Value>>,
    references: &BTreeMap<&'a str, Vec<(usize, &'a str)>>,
    copies_into: &dyn Fn(&Value) -> Option<String>,
) -> BTreeSet<String> {
    if !literals {
        return BTreeSet::new();
    }
    let mut admitted = BTreeSet::new();
    for (name, declarations) in parameters {
        let [declaration] = declarations.as_slice() else {
            continue;
        };
        let Some(id) = declaration["id"].as_str() else {
            continue;
        };
        if variables.contains_key(name) || !type_of(declaration).is_some_and(single_level_pointer) {
            continue;
        }
        let Some(uses) = references.get(name) else {
            continue;
        };
        if uses.iter().any(|(_, ref_id)| *ref_id != id) {
            continue;
        }
        let mut saw_literal_rebind = false;
        let mut ok = true;
        for &(at, _) in uses {
            let used = classify_fallback_use(&visits[at], copies_into);
            if used == LiteralFallbackUse::LiteralRebind {
                saw_literal_rebind = true;
            }
            if decide_literal_fallback(used) == Decision::Withhold {
                ok = false;
                break;
            }
        }
        if ok && saw_literal_rebind {
            admitted.insert((*name).to_owned());
        }
    }
    admitted
}

/// Dynamic transfer guard for rule 120b: admit `destination = "__qcore_literal__"`
/// only when both `source` and `destination` are unbound on the incoming state
/// and the static reader admitted `destination` as a read-only literal-fallback
/// formal.
#[must_use]
pub(crate) const fn admits_transfer(
    source_bound: bool,
    destination_bound: bool,
    static_admitted: bool,
) -> bool {
    !source_bound && !destination_bound && static_admitted
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::decision_vectors;

    fn parse_derivation(name: &str) -> PremisedDerivation {
        match name {
            "identity" => PremisedDerivation::Identity,
            "derivedBorrowed" => PremisedDerivation::DerivedBorrowed,
            "derivedExact" => PremisedDerivation::DerivedExact,
            "derivedInterior" => PremisedDerivation::DerivedInterior,
            "mixed" => PremisedDerivation::Mixed,
            other => panic!("unknown PremisedDerivation `{other}`"),
        }
    }

    fn parse_fallback_use(name: &str) -> LiteralFallbackUse {
        match name {
            "literalRebind" => LiteralFallbackUse::LiteralRebind,
            "nonLiteralRebind" => LiteralFallbackUse::NonLiteralRebind,
            "nullTest" => LiteralFallbackUse::NullTest,
            "dereference" => LiteralFallbackUse::Dereference,
            "callArgument" => LiteralFallbackUse::CallArgument,
            "copyToLocal" => LiteralFallbackUse::CopyToLocal,
            "initLocal" => LiteralFallbackUse::InitLocal,
            "return" => LiteralFallbackUse::Return,
            "write" => LiteralFallbackUse::Write,
            "address" => LiteralFallbackUse::Address,
            "other" => LiteralFallbackUse::Other,
            other => panic!("unknown LiteralFallbackUse `{other}`"),
        }
    }

    fn parse_decision(name: &str) -> Decision {
        match name {
            "admit" => Decision::Admit,
            "withhold" => Decision::Withhold,
            other => panic!("unknown Decision `{other}`"),
        }
    }

    #[test]
    fn decision_vectors_match_legacy_tables() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/derived_null_premise_literal.vectors.json"
        ));
        let mut harness = vf.harness();

        let premised_actuals = harness.assert_table(
            "premised",
            |row| {
                let t = row.bool("targets_empty");
                let u = row.bool("unknown");
                let m = row.bool("may_be_null");
                let d = parse_derivation(row.str("derivation"));
                let w = row.bool("widened");
                let n = row.bool("null_on_path");
                (t, u, m, d, w, n, premised_shape(t, u, m, d, w, n))
            },
            |row| {
                (
                    row.bool("targets_empty"),
                    row.bool("unknown"),
                    row.bool("may_be_null"),
                    parse_derivation(row.str("derivation")),
                    row.bool("widened"),
                    row.bool("null_on_path"),
                    row.expected_bool(),
                )
            },
        );
        assert_eq!(premised_actuals.as_slice(), PREMISED_VECTORS);

        let fallback_actuals = harness.assert_table(
            "fallback_use",
            |row| {
                let used = parse_fallback_use(row.str("used"));
                (used, decide_literal_fallback(used))
            },
            |row| {
                (
                    parse_fallback_use(row.str("used")),
                    parse_decision(row.expected_str()),
                )
            },
        );
        assert_eq!(fallback_actuals.as_slice(), FALLBACK_USE_VECTORS);

        harness.finish();
    }

    const LEAN: &str =
        include_str!("../../../proof/QCore/DerivedNullPremiseAndLiteralFallback.lean");

    const PREMISED_VECTORS: &[(bool, bool, bool, PremisedDerivation, bool, bool, bool)] = &[
        (
            true,
            true,
            true,
            PremisedDerivation::Identity,
            false,
            false,
            true,
        ),
        (
            true,
            true,
            true,
            PremisedDerivation::DerivedBorrowed,
            false,
            false,
            true,
        ),
        (
            true,
            true,
            true,
            PremisedDerivation::DerivedExact,
            false,
            false,
            false,
        ),
        (
            true,
            true,
            true,
            PremisedDerivation::DerivedInterior,
            false,
            false,
            false,
        ),
        (
            true,
            true,
            true,
            PremisedDerivation::Mixed,
            false,
            false,
            false,
        ),
        (
            false,
            true,
            true,
            PremisedDerivation::DerivedBorrowed,
            false,
            false,
            false,
        ),
        (
            true,
            false,
            true,
            PremisedDerivation::DerivedBorrowed,
            false,
            false,
            false,
        ),
        (
            true,
            true,
            false,
            PremisedDerivation::DerivedBorrowed,
            false,
            false,
            false,
        ),
        (
            true,
            true,
            true,
            PremisedDerivation::DerivedBorrowed,
            true,
            false,
            false,
        ),
        (
            true,
            true,
            true,
            PremisedDerivation::DerivedBorrowed,
            false,
            true,
            false,
        ),
    ];

    const FALLBACK_USE_VECTORS: &[(LiteralFallbackUse, Decision)] = &[
        (LiteralFallbackUse::LiteralRebind, Decision::Admit),
        (LiteralFallbackUse::NonLiteralRebind, Decision::Withhold),
        (LiteralFallbackUse::NullTest, Decision::Admit),
        (LiteralFallbackUse::Dereference, Decision::Admit),
        (LiteralFallbackUse::CallArgument, Decision::Withhold),
        (LiteralFallbackUse::CopyToLocal, Decision::Withhold),
        (LiteralFallbackUse::InitLocal, Decision::Withhold),
        (LiteralFallbackUse::Return, Decision::Withhold),
        (LiteralFallbackUse::Write, Decision::Withhold),
        (LiteralFallbackUse::Address, Decision::Withhold),
        (LiteralFallbackUse::Other, Decision::Withhold),
    ];

    #[test]
    fn premised_vectors_hold_and_match_lean() {
        for &(t, u, m, d, w, n, expected) in PREMISED_VECTORS {
            assert_eq!(premised_shape(t, u, m, d, w, n), expected);
        }
        let header = "def premisedVectors : List (Bool \u{d7} Bool \u{d7} Bool \u{d7} DerivationClass \u{d7} Bool \u{d7} Bool \u{d7} Bool) := [";
        let start = LEAN.find(header).expect("premisedVectors in Lean") + header.len();
        let body = &LEAN[start..];
        let end = body.find("\n]").expect("end of premisedVectors");
        let rows = body[..end]
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| line.trim_end_matches(',').to_owned())
            .collect::<Vec<_>>();
        let rust = PREMISED_VECTORS
            .iter()
            .map(|(t, u, m, d, w, n, p)| {
                format!("({t}, {u}, {m}, .{}, {w}, {n}, {p})", d.lean_name())
            })
            .collect::<Vec<_>>();
        assert_eq!(rows, rust);
    }

    #[test]
    fn fallback_use_vectors_hold_and_match_lean() {
        for &(used, expected) in FALLBACK_USE_VECTORS {
            assert_eq!(decide_literal_fallback(used), expected);
        }
        let header = "def fallbackUseVectors : List (FallbackUse \u{d7} Decision) := [";
        let start = LEAN.find(header).expect("fallbackUseVectors in Lean") + header.len();
        let body = &LEAN[start..];
        let end = body.find("\n]").expect("end of fallbackUseVectors");
        let rows = body[..end]
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(|line| line.trim_end_matches(',').to_owned())
            .collect::<Vec<_>>();
        let rust = FALLBACK_USE_VECTORS
            .iter()
            .map(|(u, d)| {
                let d = match d {
                    Decision::Admit => "admit",
                    Decision::Withhold => "withhold",
                };
                format!("(.{}, .{d})", u.lean_name())
            })
            .collect::<Vec<_>>();
        assert_eq!(rows, rust);
    }

    #[test]
    fn transfer_guard_rejects_bound_destination_or_source() {
        assert!(admits_transfer(false, false, true));
        assert!(!admits_transfer(false, true, true));
        assert!(!admits_transfer(true, false, true));
        assert!(!admits_transfer(false, false, false));
    }
}
