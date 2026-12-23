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

//! Card **R134-4** (gateway rule 116): summaries for neutral struct
//! initialisers whose every pointer store writes a neutral constant
//! (`Null`, `StringLiteral`, or `Function`) into a member of an unrebound
//! formal, releasing nothing, retaining nothing, and returning no custody.
//!
//! ## Why rule 10v withheld summaries
//!
//! Rule 10v ([`crate::pointer_store`]) withholds every W4 summary from a body
//! with an admitted pointer store: *"a caller would read `Borrowed` for the
//! formal whose object the body overwrote"*. If a caller passed a tracked
//! owner `s` (whose member `s->p` owned heap memory) or a local aggregate
//! whose member held custody, reading `init(s)` as plain `Borrowed` would
//! silently drop that obligation.
//!
//! ## Soundness of rule 116
//!
//! 1. **Callee body.** Every admitted pointer store in the body must write a
//!    neutral constant (`"null"`, `"string"`, or `"function"`, carrying no
//!    custody identity) into either a member of a frame-local record or a
//!    direct member path `F->m[.n…]` of an unrebound, unshadowed formal `F`.
//!    The validated W4 custody contract must give every formal `Borrowed` and
//!    return `None` (no release, no retention, no out-slot, no custody return).
//! 2. **Summary publication.** The summary is published as a
//!    [`RetainingContract`] with empty retentions and non-empty
//!    `overwritten_paths`, withheld from the ordinary function map
//!    ([`ResourceContracts::insert_retaining`]). Every consumer that does not
//!    check `overwritten_paths` sees an uncontracted callee.
//! 3. **Call-site discharge.** At a call site, a neutral-init summary is
//!    admitted **only** when the actual at every overwritten formal position
//!    is `&local` for a single automatic, non-pointer, non-array, non-volatile
//!    local aggregate object of the caller (`one_automatic_object` and
//!    `every_reference_is`), and on the flow `local` is untracked, holds no
//!    tracked or unknown binding on any place rooted at `local`, holds no
//!    active retention or callback registration, is not an in-place custody
//!    storage object, and holds no descriptor cell. Any other actual (a
//!    tracked owner, a formal pointer, a global, or a local carrying custody)
//!    is refused fail-closed.
//!
//! The Lean model is `QCore.NeutralInitSummary`; its decision vectors are
//! [`DECISION_VECTORS`].

use std::cell::RefCell;

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::retained_by::{OverwrittenPath, RetainingContract};
use serde_json::Value;

use crate::typed_c_ast::{children, kind};

/// The refusal of a neutral-init call whose automatic local aggregate carries
/// tracked custody, an unknown member binding, or another tracked obligation.
pub(crate) fn overwrite_description(callee: &str, holder: &str) -> String {
    format!(
        "call to neutral initialiser `{callee}` overwrites `{holder}`, whose local aggregate \
         carries tracked or undecided custody ({})",
        crate::retained_by::UNDECIDED
    )
}

/// Whether a pointer-store value code is one of rule 116's three neutral
/// constant classes (NULL, string literal, or function designator).
pub(crate) fn is_neutral_constant(code: &str) -> bool {
    matches!(code, "null" | "string" | "function")
}

/// Whether `declaration` is a rule-116 neutral-init summary: a retaining
/// declaration carrying only `overwritten_paths` beside its custody contract.
pub(crate) fn is_neutral_init_summary(declaration: &RetainingContract) -> bool {
    if declaration.overwritten_paths.is_empty() {
        return false;
    }
    let mut stripped = declaration.clone();
    stripped.overwritten_paths.clear();
    stripped == RetainingContract::custody_only(declaration.contract.clone())
}

/// The caller's actual at an overwritten formal of a neutral-init summary, as
/// modelled in `QCore.NeutralInitSummary.ActualClass`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum ActualClass {
    /// `&local` for a single automatic non-pointer, non-array, non-volatile
    /// local aggregate of the caller.
    UntrackedAggregate,
    /// A tracked owner pointer (e.g. `q_alloc()`).
    TrackedOwner,
    /// A formal pointer of the caller.
    FormalPointer,
    /// Anything else (global, static, pointer variable, expression, …).
    Other,
}

impl ActualClass {
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::UntrackedAggregate => "untracked-aggregate",
            Self::TrackedOwner => "tracked-owner",
            Self::FormalPointer => "formal-pointer",
            Self::Other => "other",
        }
    }
}

/// The call-site decision for a neutral-init summary: pure function of the
/// actual class and whether any custody/obligation is rooted at the aggregate.
/// `QCore.NeutralInitSummary.decideCall` is the same function.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CallDecision {
    Admit,
    RefuseActual,
    RefuseCarried,
}

impl CallDecision {
    #[cfg(test)]
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Admit => "admit",
            Self::RefuseActual => "refuse-actual",
            Self::RefuseCarried => "refuse-carried",
        }
    }
}

/// Pure call-site decision (`QCore.NeutralInitSummary.decideCall`).
pub(crate) fn decide_call(actual: ActualClass, carries: bool) -> CallDecision {
    match actual {
        ActualClass::UntrackedAggregate if !carries => CallDecision::Admit,
        ActualClass::UntrackedAggregate => CallDecision::RefuseCarried,
        ActualClass::TrackedOwner | ActualClass::FormalPointer | ActualClass::Other => {
            CallDecision::RefuseActual
        }
    }
}

/// Decision vectors shared with `proof/QCore/NeutralInitSummary.lean`
/// (`decisionVectors`): `(actual, carries, decision)`.
#[cfg(test)]
pub(crate) const DECISION_VECTORS: &[(&str, bool, &str)] = &[
    ("untracked-aggregate", false, "admit"),
    ("untracked-aggregate", true, "refuse-carried"),
    ("tracked-owner", false, "refuse-actual"),
    ("tracked-owner", true, "refuse-actual"),
    ("formal-pointer", false, "refuse-actual"),
    ("formal-pointer", true, "refuse-actual"),
    ("other", false, "refuse-actual"),
    ("other", true, "refuse-actual"),
];

/// What a body's neutral pointer stores state for its callers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Stated {
    overwritten: Vec<OverwrittenPath>,
    parameter_names: Vec<Option<String>>,
}

thread_local! {
    /// Set only while [`infer`] validates one body; the summary gate reads it.
    static DERIVING: RefCell<Option<Option<Stated>>> = const { RefCell::new(None) };
}

/// The summary gate's question (rule 10v's `has_pointer_store` relaxed for
/// rule 116): while [`infer`] validates a body, whether every admitted pointer
/// store of `cfg` writes a neutral constant (`Null`, `StringLiteral`, or
/// `Function`) into a member of a formal (`F->m[.n…]`) or of a frame record,
/// with at least one formal member overwritten. Outside [`infer`] it is
/// always `false`.
pub(crate) fn summary_admits(
    cfg: &crate::legacy_c::LegacyCfg,
    parameters: &[Option<String>],
) -> bool {
    crate::legacy_c::cfg_reuse::unkeyed_read();
    DERIVING.with(|cell| {
        let mut slot = cell.borrow_mut();
        let Some(kept) = slot.as_mut() else {
            return false;
        };
        let stated = statement(cfg, parameters);
        let admitted = stated.is_some();
        *kept = stated;
        admitted
    })
}

/// Each admitted neutral pointer store of `cfg` as its callers must see it, or
/// `None` when any store is not a neutral constant into a formal member (or a
/// frame record) or no formal member is overwritten.
fn statement(cfg: &crate::legacy_c::LegacyCfg, parameters: &[Option<String>]) -> Option<Stated> {
    let index = |name: &str| parameters.iter().position(|p| p.as_deref() == Some(name));
    let mut overwritten = Vec::new();
    for node in &cfg.nodes {
        let crate::legacy_c::LegacyInstruction::PointerStore { store, .. } = &node.instruction
        else {
            continue;
        };
        if !is_neutral_constant(store.value) {
            return None;
        }
        let Some(root) = index(&store.root) else {
            // A member of this frame's own record object: no caller sees it.
            if store.owner.is_none() {
                continue;
            }
            return None;
        };
        let fields = store
            .place
            .strip_prefix(store.root.as_str())
            .and_then(|rest| rest.strip_prefix("->"))
            .map(|rest| rest.split('.').map(str::to_owned).collect::<Vec<_>>())?;
        if fields.iter().any(|field| {
            field.is_empty() || !field.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
        }) {
            return None;
        }
        let path = OverwrittenPath { root, fields };
        if !overwritten.contains(&path) {
            overwritten.push(path);
        }
    }
    (!overwritten.is_empty()).then(|| Stated {
        overwritten,
        parameter_names: parameters.to_vec(),
    })
}

/// Find the unique `ParmVarDecl` id for `formal_name` in `function`'s AST.
fn formal_decl_id<'a>(function: &'a Value, formal_name: &str) -> Option<&'a str> {
    let mut found = Vec::new();
    for child in children(function) {
        if kind(child) == "ParmVarDecl"
            && child["name"].as_str() == Some(formal_name)
            && let Some(id) = child["id"].as_str()
        {
            found.push(id);
        }
    }
    match found.as_slice() {
        [id] if !id.is_empty() => Some(*id),
        _ => None,
    }
}

/// The neutral-init summary of `name`: the validated W4 contract of the body
/// with rule 10v's gate relaxed for its neutral-constant pointer stores, every
/// formal `Borrowed` and a `None` result, every overwritten formal unrebound
/// and unshadowed in the Clang AST, and `overwritten_paths` recording every
/// overwritten formal member path; `None` otherwise (the call stays
/// uncontracted).
pub(crate) fn infer(
    tokens: &[crate::legacy_c::Token],
    name: &str,
    environment: &ResourceContracts,
    validate: impl Fn(
        &[crate::legacy_c::Token],
        &str,
        &ResourceContracts,
    ) -> Option<ResourceFunctionContract>,
) -> Option<RetainingContract> {
    DERIVING.with(|cell| *cell.borrow_mut() = Some(None));
    let contract = validate(tokens, name, environment);
    let stated = DERIVING.with(|cell| cell.borrow_mut().take().flatten());
    let (contract, stated) = (contract?, stated?);
    let neutral = ResourceFunctionContract {
        parameters: vec![ResourceParameterMode::Borrowed; contract.parameters.len()],
        result: ResourceReturnMode::None,
        ..ResourceFunctionContract::default()
    };
    if contract != neutral
        || stated
            .overwritten
            .iter()
            .any(|path| path.root >= contract.parameters.len())
    {
        return None;
    }
    // Verify every overwritten formal is unrebound and unshadowed in the
    // function's Clang AST (fail-closed if AST is unavailable).
    let ast = crate::typed_access_path::StatementIndex::read(name)?;
    for path in &stated.overwritten {
        let formal_name = stated.parameter_names.get(path.root)?.as_deref()?;
        let decl_id = formal_decl_id(&ast.function, formal_name)?;
        if !crate::legacy_c::formal_declaration::every_reference_is_the_formal(
            &ast.function,
            formal_name,
        ) || !crate::member_store_retention::unrebound(&ast.function, decl_id)
        {
            return None;
        }
    }
    let mut retaining = RetainingContract::custody_only(contract);
    retaining.overwritten_paths = stated.overwritten;
    Some(retaining)
}

#[cfg(test)]
#[path = "../tests/unit/neutral_init_summary.rs"]
mod tests;
