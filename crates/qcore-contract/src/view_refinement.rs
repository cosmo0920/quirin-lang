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

//! Built-in type targets and the closed refinement prelude (card
//! **R131-CONST-REFINES-MUT**, contract specification §C04.23.6, gateway rule
//! 113; USER DECISIONS 2026-12-06: "Teach const-refines-mut", traits for
//! built-in contract types, refinement types implemented by (type) traits in
//! a closed prelude, enabled explicitly per module or per function, and the
//! five points of mathematical consistency).
//!
//! # The ordering
//!
//! A position's contract is a pair (precondition `P`, guarantee `Q`). `V ⊑ M`,
//! read "M refines V", holds iff `P_V ⇒ P_M` and `Q_M ⇒ Q_V`. The refining
//! side is the detailed model and is always written on the right. A `borrow
//! const` model parameter needs only shared access and promises no write
//! through the pointer, so `ptr<mut, _> ⊑ borrow<'a, const, _>` at a
//! parameter position. The reverse has no impl (Lean
//! `mut_borrow_does_not_refine_const_ptr`).
//!
//! # The prelude
//!
//! [`PRELUDE_SOURCE`] is the only module that may hold an impl for a built-in
//! type. It declares the relation traits
//! (`qcore_frontend::contract_trait::PRELUDE_RELATION_TRAITS`), each of the
//! capability `refinement`, whose items are all of kind `relation`: a
//! proposition, never data, so no item takes a value, `quant #overwritable`
//! on one is ill-formed (`QT017`) and no impl writes one (`QT017`). Each impl
//! states its position role (`quant #role parameter|result`) and names the
//! Lean theorem that proves it lawful (`quant #witness THEOREM;`), which must
//! be one of [`WITNESSES`] (`QT018`). [`check_prelude`] checks all of it; the
//! shipped prelude is checked once, and a failure refuses every lookup.
//!
//! # Matching
//!
//! A relation is propositional: a use is admitted when at least one enabled,
//! lawful derivation exists, and several derivations of one proposition are
//! not ambiguous (C04.23.6 point 4). A derivation is one prelude impl whose
//! role is the position's role and whose target and view patterns match the
//! model and view types. A type variable binds only a non-pointer type (a
//! scalar or a nominal), so a pointer-to-pointer position never matches. The
//! lookup does **not** compose chains (`A ⊑ B ⊑ C`): it is sound and
//! incomplete. Lean proves that the relation the prelude generates, closed
//! under reflexivity and transitivity, is a preorder contained in the
//! semantic refinement.
//!
//! Lean model: `proof/QCore/ViewRefinement.lean`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use qcore_frontend::contract_trait::{
    ContractImplDecl, ContractImplTarget, ContractInjection, is_prelude_relation,
    scan_contract_traits,
};

use crate::contract_trait::{Refusal, TraitCode};

/// The logical name the prelude's refusals carry.
pub const PRELUDE_MODULE: &str = "<prelude>/view_refinement.qv";

/// The closed refinement prelude shipped with the checker (C04.23.6). Every
/// impl names its Lean witness in `QCore.ViewRefinement`.
pub const PRELUDE_SOURCE: &str = "module contract;

// The closed refinement prelude (contract specification C04.23.6, gateway
// rule 113). The only module that may hold an impl for a built-in type.

trait RefinesView<V>: refinement {
    // `V ⊑ Self` at the impl's role: every custody fact a view position typed
    // V can state holds whenever the model position typed Self holds.
    refines: relation;
};

// A `borrow const` model parameter refines a `ptr<mut>` view parameter: it
// needs only shared access and promises no write through the pointer.
impl<'a, T, U> RefinesView<ptr<mut, U>> for type borrow<'a, const, T> {
    quant #role parameter;
    quant #witness const_borrow_refines_mut_ptr;
    quant #note \"no write through the pointer during the call (the model's const)\";
};
";

/// The Lean theorems (in `QCore.ViewRefinement`) a prelude impl may name as
/// its witness. A test checks that each is a theorem of that module.
pub const WITNESSES: [&str; 1] = ["const_borrow_refines_mut_ptr"];

/// The capability every relation trait refines.
pub const REFINEMENT: &str = "refinement";

/// The kind of every relation item.
pub const RELATION: &str = "relation";

/// The role of a position (C04.23.6 point 2): a parameter, where the callee
/// acts on what the caller passed, or the result, which the caller receives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Parameter,
    Result,
}

impl Role {
    /// The spelling `quant #role` takes.
    #[must_use]
    pub const fn spelling(self) -> &'static str {
        match self {
            Self::Parameter => "parameter",
            Self::Result => "result",
        }
    }

    fn from_spelling(word: &str) -> Option<Self> {
        match word {
            "parameter" => Some(Self::Parameter),
            "result" => Some(Self::Result),
            _ => None,
        }
    }
}

const SCALARS: &[&str] = &[
    "bool", "i8", "i16", "i32", "i64", "isize", "u8", "u16", "u32", "u64", "usize", "f32", "f64",
    "unit",
];

/// A built-in contract type, or a pattern over one.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ty {
    Scalar(String),
    /// A nominal (`Chunk`), or in a pattern a type variable.
    Named(String),
    Ptr(String, Box<Ty>),
    Borrow(String, String, Box<Ty>),
    Own(Box<Ty>),
}

impl Ty {
    fn is_pointer(&self) -> bool {
        matches!(self, Self::Ptr(..) | Self::Borrow(..) | Self::Own(_))
    }
}

/// Split `text` at its top-level commas.
fn top_level_args(text: &str) -> Vec<&str> {
    let mut depth = 0_i32;
    let mut start = 0;
    let mut parts = Vec::new();
    for (index, c) in text.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn identifier(word: &str) -> bool {
    let mut chars = word.chars();
    chars
        .next()
        .is_some_and(|c| c == '_' || c.is_ascii_alphabetic())
        && chars.all(|c| c == '_' || c.is_ascii_alphanumeric())
}

fn lifetime(word: &str) -> bool {
    word.strip_prefix('\'').is_some_and(identifier)
}

fn mutability(word: &str) -> bool {
    matches!(word, "mut" | "const")
}

/// Parse a type (whitespace ignored).
fn parse_type(text: &str) -> Result<Ty, String> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    parse_compact(&compact)
}

fn parse_compact(text: &str) -> Result<Ty, String> {
    let bad = || format!("`{text}` is not a built-in contract type");
    let inner = |prefix: &str| {
        text.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix('>'))
    };
    if let Some(args) = inner("ptr<") {
        return match top_level_args(args).as_slice() {
            [m, pointee] if mutability(m) => {
                Ok(Ty::Ptr((*m).to_owned(), Box::new(parse_compact(pointee)?)))
            }
            _ => Err(bad()),
        };
    }
    if let Some(args) = inner("borrow<") {
        return match top_level_args(args).as_slice() {
            [l, m, pointee] if lifetime(l) && mutability(m) => Ok(Ty::Borrow(
                (*l).to_owned(),
                (*m).to_owned(),
                Box::new(parse_compact(pointee)?),
            )),
            _ => Err(bad()),
        };
    }
    if let Some(pointee) = inner("own<") {
        return Ok(Ty::Own(Box::new(parse_compact(pointee)?)));
    }
    if SCALARS.contains(&text) {
        return Ok(Ty::Scalar(text.to_owned()));
    }
    if identifier(text) {
        return Ok(Ty::Named(text.to_owned()));
    }
    Err(bad())
}

/// The variables a pattern names, checked against the impl's generics.
fn check_variables(pattern: &Ty, generics: &BTreeSet<String>) -> Result<(), String> {
    match pattern {
        Ty::Scalar(_) | Ty::Named(_) => Ok(()),
        Ty::Ptr(_, pointee) | Ty::Own(pointee) => check_variables(pointee, generics),
        Ty::Borrow(l, _, pointee) => {
            if !generics.contains(l) {
                return Err(format!(
                    "lifetime `{l}` is not a generic of the impl (a prelude impl is generic over \
                     every lifetime it names)"
                ));
            }
            check_variables(pointee, generics)
        }
    }
}

/// Match `concrete` against `pattern`, binding the impl's variables
/// consistently. A type variable binds only a non-pointer type.
fn matches(
    pattern: &Ty,
    concrete: &Ty,
    generics: &BTreeSet<String>,
    bound: &mut BTreeMap<String, Ty>,
) -> bool {
    fn bind(bound: &mut BTreeMap<String, Ty>, name: &str, value: Ty) -> bool {
        match bound.get(name) {
            Some(known) => *known == value,
            None => {
                bound.insert(name.to_owned(), value);
                true
            }
        }
    }
    match (pattern, concrete) {
        (Ty::Named(variable), value) if generics.contains(variable) => {
            !value.is_pointer() && bind(bound, variable, value.clone())
        }
        (Ty::Ptr(pm, pp), Ty::Ptr(cm, cp)) => pm == cm && matches(pp, cp, generics, bound),
        (Ty::Own(pp), Ty::Own(cp)) => matches(pp, cp, generics, bound),
        (Ty::Borrow(pl, pm, pp), Ty::Borrow(cl, cm, cp)) => {
            let lifetime_agrees = if generics.contains(pl) {
                bind(bound, pl, Ty::Named(cl.clone()))
            } else {
                pl == cl
            };
            lifetime_agrees && pm == cm && matches(pp, cp, generics, bound)
        }
        (p, c) => p == c,
    }
}

/// One checked prelude impl.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreludeImpl {
    pub trait_name: String,
    pub role: Role,
    pub witness: String,
    /// `impl<...> TRAIT<ARGS> for type TARGET`, as written.
    pub written: String,
    pub notes: Vec<String>,
    generics: BTreeSet<String>,
    view: Ty,
    target: Ty,
}

/// One derivation of a relation at a position: the prelude impl that admits
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Derivation {
    pub trait_name: String,
    pub witness: String,
    pub written: String,
}

/// The checked prelude.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prelude {
    pub traits: BTreeSet<String>,
    pub impls: Vec<PreludeImpl>,
}

impl Prelude {
    /// Every derivation of `trait_name` at `role` relating the view type
    /// `view` to the refining model type `model` (`view ⊑ model`). Empty when
    /// none matches; several are admitted alike (C04.23.6 point 4). Types the
    /// pattern language does not read match nothing.
    #[must_use]
    pub fn derivations(
        &self,
        trait_name: &str,
        role: Role,
        model: &str,
        view: &str,
    ) -> Vec<Derivation> {
        let (Ok(model), Ok(view)) = (parse_type(model), parse_type(view)) else {
            return Vec::new();
        };
        self.impls
            .iter()
            .filter(|implementation| {
                let mut bound = BTreeMap::new();
                implementation.trait_name == trait_name
                    && implementation.role == role
                    && matches(
                        &implementation.target,
                        &model,
                        &implementation.generics,
                        &mut bound,
                    )
                    && matches(
                        &implementation.view,
                        &view,
                        &implementation.generics,
                        &mut bound,
                    )
            })
            .map(|implementation| Derivation {
                trait_name: implementation.trait_name.clone(),
                witness: implementation.witness.clone(),
                written: implementation.written.clone(),
            })
            .collect()
    }
}

/// Check a prelude text (`QT001`-`QT018`); the shipped one is
/// [`PRELUDE_SOURCE`].
pub fn check_prelude(source: &str) -> Result<Prelude, Refusal> {
    let syntax = scan_contract_traits(source).map_err(|e| (TraitCode::Qt001, e.to_string()))?;
    if !syntax.vias.is_empty() || !syntax.uses.is_empty() {
        return Err((
            TraitCode::Qt001,
            "the prelude declares relation traits and their impls only".into(),
        ));
    }
    let mut traits: BTreeMap<String, usize> = BTreeMap::new();
    for declaration in &syntax.traits {
        let name = &declaration.name;
        let refuse = |message: String| {
            (
                TraitCode::Qt002,
                format!("prelude trait `{name}`: {message}"),
            )
        };
        if !is_prelude_relation(name) {
            return Err(refuse("is not a prelude relation trait name".into()));
        }
        if declaration.capability != REFINEMENT {
            return Err(refuse(format!(
                "refines `{}`; a relation trait refines `{REFINEMENT}`",
                declaration.capability
            )));
        }
        if declaration.params.len() != 1 || !identifier(&declaration.params[0]) {
            return Err(refuse(
                "takes exactly one type parameter, the view type".into(),
            ));
        }
        if declaration.items.is_empty() {
            return Err(refuse("states no relation item".into()));
        }
        for item in &declaration.items {
            if item.overwritable {
                return Err((
                    TraitCode::Qt017,
                    format!(
                        "prelude trait `{name}` marks the relation item `{}` `quant \
                         #overwritable;`: relation items are always sealed (overriding a proof \
                         is meaningless)",
                        item.name
                    ),
                ));
            }
            if item.sealed {
                return Err((
                    TraitCode::Qt014,
                    format!(
                        "prelude trait `{name}` marks `{}` `quant #sealed;`, which closes \
                         nothing",
                        item.name
                    ),
                ));
            }
            if item.kind != RELATION || item.default.is_some() {
                return Err(refuse(format!(
                    "item `{}` must be `NAME: {RELATION};`: a relation trait carries no data",
                    item.name
                )));
            }
        }
        if declaration
            .injections
            .iter()
            .any(|injected| matches!(injected, ContractInjection::Clause(_)))
        {
            return Err((
                TraitCode::Qt016,
                format!("prelude trait `{name}` injects a clause; a relation trait injects none"),
            ));
        }
        if traits
            .insert(name.clone(), declaration.params.len())
            .is_some()
        {
            return Err(refuse("is declared twice".into()));
        }
    }
    for name in qcore_frontend::contract_trait::PRELUDE_RELATION_TRAITS {
        if !traits.contains_key(name) {
            return Err((
                TraitCode::Qt002,
                format!("the prelude does not declare the relation trait `{name}`"),
            ));
        }
    }
    let mut impls: Vec<PreludeImpl> = Vec::new();
    for implementation in &syntax.impls {
        let checked = check_prelude_impl(implementation, &traits)?;
        if impls.iter().any(|known| {
            known.trait_name == checked.trait_name
                && known.role == checked.role
                && known.target == checked.target
                && known.view == checked.view
        }) {
            return Err((
                TraitCode::Qt005,
                format!("the prelude states `{}` twice", checked.written),
            ));
        }
        impls.push(checked);
    }
    Ok(Prelude {
        traits: traits.into_keys().collect(),
        impls,
    })
}

fn check_prelude_impl(
    implementation: &ContractImplDecl,
    traits: &BTreeMap<String, usize>,
) -> Result<PreludeImpl, Refusal> {
    let trait_name = &implementation.trait_name;
    let target_text = match &implementation.target {
        ContractImplTarget::Type(text) => text.clone(),
        ContractImplTarget::Function(function) => {
            return Err((
                TraitCode::Qt017,
                format!(
                    "impl {trait_name} for {function}: a relation trait takes no function impl \
                     (its items are sealed propositions)"
                ),
            ));
        }
    };
    let written = format!(
        "impl<{}> {trait_name}<{}> for type {target_text}",
        implementation.generics.join(", "),
        implementation.trait_args.join(", ")
    );
    let refuse = |code: TraitCode, message: &str| (code, format!("{written}: {message}"));
    if implementation.namespace.is_some() {
        return Err(refuse(
            TraitCode::Qt003,
            "a prelude trait is never qualified",
        ));
    }
    let Some(arity) = traits.get(trait_name) else {
        return Err(refuse(TraitCode::Qt003, "names no prelude relation trait"));
    };
    if implementation.trait_args.len() != *arity {
        return Err(refuse(
            TraitCode::Qt002,
            "gives the trait a different number of arguments than it declares",
        ));
    }
    if !implementation.items.is_empty() {
        return Err(refuse(
            TraitCode::Qt017,
            "writes a relation item: relation items are sealed and take no value",
        ));
    }
    if implementation
        .injections
        .iter()
        .any(|injected| matches!(injected, ContractInjection::Clause(_)))
    {
        return Err(refuse(
            TraitCode::Qt016,
            "a relation impl injects no clause",
        ));
    }
    let mut generics = BTreeSet::new();
    for generic in &implementation.generics {
        if !(identifier(generic) || lifetime(generic)) || !generics.insert(generic.clone()) {
            return Err(refuse(
                TraitCode::Qt001,
                "generics are distinct type variables and lifetimes",
            ));
        }
    }
    let target = parse_type(&target_text).map_err(|e| refuse(TraitCode::Qt007, &e))?;
    let view =
        parse_type(&implementation.trait_args[0]).map_err(|e| refuse(TraitCode::Qt007, &e))?;
    for pattern in [&target, &view] {
        check_variables(pattern, &generics).map_err(|e| refuse(TraitCode::Qt007, &e))?;
    }
    let role = implementation
        .role
        .as_deref()
        .and_then(Role::from_spelling)
        .ok_or_else(|| {
            refuse(
                TraitCode::Qt007,
                "states no `quant #role parameter;` or `quant #role result;`",
            )
        })?;
    let witness = match &implementation.witness {
        None => {
            return Err(refuse(
                TraitCode::Qt018,
                "names no Lean witness (`quant #witness THEOREM;`): an impl without a proof is \
                 refused",
            ));
        }
        Some(witness) if !WITNESSES.contains(&witness.as_str()) => {
            return Err(refuse(
                TraitCode::Qt018,
                &format!("names `{witness}`, which is no theorem of QCore.ViewRefinement"),
            ));
        }
        Some(witness) => witness.clone(),
    };
    Ok(PreludeImpl {
        trait_name: trait_name.clone(),
        role,
        witness,
        written,
        notes: implementation
            .injections
            .iter()
            .filter_map(|injected| match injected {
                ContractInjection::Note(text) => Some(text.clone()),
                ContractInjection::Clause(_) => None,
            })
            .collect(),
        generics,
        view,
        target,
    })
}

/// The shipped prelude, checked once. A failure refuses every lookup.
pub fn prelude() -> Result<&'static Prelude, String> {
    static PRELUDE: OnceLock<Result<Prelude, Refusal>> = OnceLock::new();
    PRELUDE
        .get_or_init(|| check_prelude(PRELUDE_SOURCE))
        .as_ref()
        .map_err(|(code, message)| format!("{PRELUDE_MODULE}: {code}: {message}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_prelude_checks() {
        let prelude = prelude().expect("the shipped prelude checks");
        assert_eq!(prelude.impls.len(), 1);
        assert_eq!(prelude.impls[0].witness, "const_borrow_refines_mut_ptr");
        assert_eq!(prelude.impls[0].role, Role::Parameter);
    }

    #[test]
    fn matching_follows_the_ordering_and_the_role() {
        let prelude = prelude().unwrap();
        let derive = |role, model: &str, view: &str| {
            prelude.derivations("RefinesView", role, model, view).len()
        };
        // ptr<mut> ⊑ borrow<const> at a parameter.
        assert_eq!(
            derive(Role::Parameter, "borrow<'call,const,Chunk>", "ptr<mut,u8>"),
            1
        );
        // The reverse direction, and a mut borrow, have no derivation.
        assert_eq!(
            derive(Role::Parameter, "ptr<mut,u8>", "borrow<'call,const,Chunk>"),
            0
        );
        assert_eq!(
            derive(Role::Parameter, "borrow<'call,mut,Chunk>", "ptr<const,u8>"),
            0
        );
        // A parameter-role impl at the result position.
        assert_eq!(
            derive(Role::Result, "borrow<'call,const,Chunk>", "ptr<mut,u8>"),
            0
        );
        // A type variable never binds a pointer.
        assert_eq!(
            derive(
                Role::Parameter,
                "borrow<'call,const,ptr<mut,u8>>",
                "ptr<mut,ptr<mut,u8>>"
            ),
            0
        );
        // A raw `ptr<const>` model is not a `borrow const`.
        assert_eq!(derive(Role::Parameter, "ptr<const,u8>", "ptr<mut,u8>"), 0);
    }
}
