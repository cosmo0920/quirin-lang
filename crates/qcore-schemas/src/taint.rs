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

//! Linux-kernel-style monotonic taint flags for plugin-defined contract
//! extensions and unproved/out-of-tree evidence (`proof/QCore/Taint.lean`).
//!
//! Individual provider plugins may declare domain-specific contract elements
//! (e.g., yyjson SIMD cell guardrails, LuaJIT longjmp classes, WAMR linear-
//! memory rules) without supplying a Lean 4 soundness proof. Any result that
//! rests on such an extension is automatically stamped with
//! [`TaintFlag::PluginExtensionNoLeanProof`] (`P`). Taint propagates
//! monotonically (`join = union`) across function, unit, and run composition
//! and can never be cleared.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// One Linux-kernel-style taint bit carried on plugin responses, evidence, and
/// composed audit verdicts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaintFlag {
    /// (`P`) Result rests on a plugin-defined contract extension without a
    /// Lean 4 soundness proof.
    PluginExtensionNoLeanProof,
    /// (`O`) Result rests on an out-of-tree / external provider outside the
    /// repository's shipped provider set.
    OutOfTreeProvider,
    /// (`U`) Result rests on a contract not backed by a verified
    /// `contracts.lock` pin.
    UnpinnedContract,
}

impl TaintFlag {
    /// Single-character Linux-kernel-style taint code.
    #[must_use]
    pub const fn code(self) -> char {
        match self {
            Self::PluginExtensionNoLeanProof => 'P',
            Self::OutOfTreeProvider => 'O',
            Self::UnpinnedContract => 'U',
        }
    }

    /// Canonical machine-readable name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::PluginExtensionNoLeanProof => "plugin_extension_no_lean_proof",
            Self::OutOfTreeProvider => "out_of_tree_provider",
            Self::UnpinnedContract => "unpinned_contract",
        }
    }
}

/// Monotonic set of active [`TaintFlag`]s (`QCore.Taint.TaintMask`).
///
/// Empty means untainted (backed by Lean-proved core semantics and pinned
/// contracts); non-empty means tainted with the union of all contributing
/// flags.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct TaintMask(BTreeSet<TaintFlag>);

impl TaintMask {
    /// The untainted (empty) mask.
    #[must_use]
    pub const fn empty() -> Self {
        Self(BTreeSet::new())
    }

    /// Construct a mask containing a single flag.
    #[must_use]
    pub fn singleton(flag: TaintFlag) -> Self {
        let mut set = BTreeSet::new();
        set.insert(flag);
        Self(set)
    }

    /// Construct a mask for a plugin extension given its optional Lean 4
    /// theorem family: `None` (or blank) forces
    /// [`TaintFlag::PluginExtensionNoLeanProof`].
    #[must_use]
    pub fn for_plugin_extension(lean_theorem_family: Option<&str>) -> Self {
        match lean_theorem_family.map(str::trim) {
            Some(family) if !family.is_empty() => Self::empty(),
            _ => Self::singleton(TaintFlag::PluginExtensionNoLeanProof),
        }
    }

    /// Whether the mask is empty (untainted).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether any taint flag is set.
    #[must_use]
    pub fn is_tainted(&self) -> bool {
        !self.0.is_empty()
    }

    /// Whether `flag` is present.
    #[must_use]
    pub fn contains(&self, flag: TaintFlag) -> bool {
        self.0.contains(&flag)
    }

    /// Add `flag` monotonically (taint is never removed).
    pub fn insert(&mut self, flag: TaintFlag) {
        self.0.insert(flag);
    }

    /// Monotonic semilattice join (`self ∪ other`).
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        Self(self.0.union(&other.0).copied().collect())
    }

    /// Compact Linux-kernel-style code string (e.g. `"P"`, `"PO"`, or `""`).
    #[must_use]
    pub fn codes(&self) -> String {
        self.0.iter().map(|flag| flag.code()).collect()
    }

    /// Iterate active flags in canonical order.
    pub fn iter(&self) -> impl Iterator<Item = TaintFlag> + '_ {
        self.0.iter().copied()
    }
}

impl fmt::Display for TaintMask {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            f.write_str("UNTAINTED")
        } else {
            write!(f, "TAINT[{}]", self.codes())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taint_join_is_monotonic_commutative_and_associative() {
        let none = TaintMask::empty();
        let p = TaintMask::singleton(TaintFlag::PluginExtensionNoLeanProof);
        let o = TaintMask::singleton(TaintFlag::OutOfTreeProvider);
        let u = TaintMask::singleton(TaintFlag::UnpinnedContract);

        assert!(!none.is_tainted());
        assert_eq!(none.to_string(), "UNTAINTED");
        assert_eq!(p.join(&none), p);
        assert_eq!(p.join(&o), o.join(&p));
        assert_eq!(p.join(&o).join(&u), p.join(&o.join(&u)));
        assert_eq!(p.join(&p), p);
        assert!(p.join(&o).is_tainted());
        assert_eq!(p.join(&o).to_string(), "TAINT[PO]");
    }

    #[test]
    fn missing_lean_proof_forces_plugin_extension_taint() {
        let tainted = TaintMask::for_plugin_extension(None);
        assert!(tainted.contains(TaintFlag::PluginExtensionNoLeanProof));
        let blank = TaintMask::for_plugin_extension(Some("   "));
        assert!(blank.contains(TaintFlag::PluginExtensionNoLeanProof));
        let proved = TaintMask::for_plugin_extension(Some("QCore.VerdictSemigroup"));
        assert!(!proved.is_tainted());
    }
}
