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

//! Card **CG10-MEMBER-STORE-RETAINED-BY** (gateway rule 70): a formal's
//! pointer stored into a member of another formal's object is a retention,
//! `retained_by(q, F.m…)`, published in the function's summary.
//!
//! USER DECISION 2026-11-20 on round 3's decision class 1, question 2: "Read
//! it as retention, option 1 with creating the relevant proof(s)."
//!
//! ## The store (rule 10v's missing owner premise, Q36's example C)
//!
//! Rule 10v refuses `s->p = q` for a formal `q` because nothing states who
//! owns `*s` or bounds `*q`'s lifetime by it. Rule 70 supplies that premise
//! the way the contract specification already spells it for a callee
//! (§C04.14.3, `resource_retained_by(P, FORMAL.FIELD)`): the holder is the
//! member path `F.m…` of the caller's object, the body takes **no custody**
//! of `q`, and the obligation that `*q` outlives the holder (or that the
//! holder is reset first) moves to every caller through the summary. The
//! store is read only when:
//!
//! 1. the destination is `F->m[.n…]`: a formal `F`'s pointee reached through
//!    no pointer but `F` (the member lies in `*F`);
//! 2. the value is a formal `q` of object-pointer type (rule 10v's
//!    `formal-pointer` class), distinct from `F`;
//! 3. neither `F` nor `q` is ever rebound in the body (no assignment,
//!    compound assignment, increment, decrement or address-of): the holder
//!    path and the retained pointer are the caller's actuals;
//! 4. on the flow, at the node: `F` and the member's object are untracked
//!    (rule 10v's owner premise; P-CG11-CALLER-SLOT for the old value), no
//!    binding of a place rooted at `F` carries a target or is unknown, and
//!    `q` is bound to no identity on any reaching path (the body holds no
//!    custody of it).
//!
//! A failing premise is rule 10v's own refusal, byte for byte.
//!
//! ## The summary (rule 10v's summary gate)
//!
//! Rule 10v withholds every summary from a body with a pointer store: a
//! caller would read `Borrowed` for the formal whose object was overwritten.
//! Rule 70 publishes, instead of an ordinary summary, a **retention summary**:
//! the body's validated W4 contract (every formal `Borrowed`, a `None`
//! result; the gate relaxed for exactly this body's admitted stores), plus a
//! path retention for each rule-70 store and an overwritten path for every
//! admitted pointer store into a member of a formal. It is installed as a
//! retaining declaration ([`ResourceContracts::insert_retaining`]), so every
//! consumer that knows nothing of retention sees an uncontracted callee, and
//! route G decides each call with rule 12t's table: the caller keeps custody
//! of `q`'s object and must show it outlives the holder (a static or null
//! actual), or a record is kept and refuses a release while held and an exit
//! while held (`retention-undecided`), never `Safe`.
//!
//! **Function pointers** (the subclass) carry no lifetime: a store of a value
//! rule 10v reads as function-pointer typed adds an overwritten path and no
//! retention. Every overwritten path, retained or not, must be a path holder
//! of the caller's own unrebound, untracked formal at the call (rule 12t's
//! premise P-HOLDER-PATH-STABLE); otherwise the call refuses whatever the
//! value, which carries P-CG11-CALLER-SLOT up one frame.
//!
//! A body with no rule-70 store keeps rule 10v's summary gate unchanged.
//!
//! The Lean model is `QCore.MemberStoreRetention`; [`DECISION_VECTORS`] are
//! shared with it.

use std::cell::RefCell;

use qcore_schemas::contract::{
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
};
use qcore_schemas::retained_by::{OverwrittenPath, PathRetention, RetainingContract};
use serde_json::Value;

use crate::pointer_store::{Decision, OwnerClass, ValueClass, ValueReading};
use crate::typed_access_path::{is_pointer_type, qual, strip};
use crate::typed_c_ast::{children, kind};
use crate::typed_place::{Decision as PlaceDecision, RootKind, StepKind, TypedPlace};

/// The value code a rule-70 store carries ([`ValueClass::RetainedFormal`]).
pub(crate) const RETAINED: &str = "retained-formal";

/// The refusal of a call whose derived retention summary overwrote a member
/// path that is not a path holder of the calling function.
pub(crate) fn overwrite_description(callee: &str, holder: &str) -> String {
    format!(
        "call to `{callee}` overwrites `{holder}`, which is not a member path of an unrebound \
         formal this body holds no custody of ({})",
        crate::retained_by::UNDECIDED
    )
}

/// The flow's decision for a rule-70 store: whether the retained formal
/// carries an identity on some reaching path, and the destination's owner.
/// `QCore.MemberStoreRetention.decideRetained` is the same function.
pub(crate) fn decide(carries: bool, owner: OwnerClass) -> Decision {
    if carries {
        return Decision::NamedValue;
    }
    match owner {
        OwnerClass::Untracked => Decision::Admit,
        OwnerClass::Tracked => Decision::OwnedField,
        OwnerClass::Unresolved => Decision::UnresolvedOwner,
    }
}

/// The decision vectors shared with `proof/QCore/MemberStoreRetention.lean`
/// (`decisionVectors`): `(carries, owner, decision)`.
#[cfg(test)]
pub(crate) const DECISION_VECTORS: &[(bool, &str, &str)] = &[
    (false, "untracked", "admit"),
    (false, "tracked", "owned-field"),
    (false, "unresolved", "unresolved-owner"),
    (true, "untracked", "named-value"),
    (true, "tracked", "named-value"),
    (true, "unresolved", "named-value"),
];

/// Classification of a member-store value's origin for rule 70's extended
/// retention check (`QCore.MemberStoreRetention.ValueOrigin`).
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValueOrigin {
    DirectFormal,
    FormalObjectCast,
    LocalFormalAlias,
    ReboundAlias,
    StaticLocal,
    OwnedLocal,
    SelfPointer,
    FunctionPtrTarget,
    TrackedResultHolder,
}

#[cfg(test)]
impl ValueOrigin {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::DirectFormal => "direct-formal",
            Self::FormalObjectCast => "formal-object-cast",
            Self::LocalFormalAlias => "local-formal-alias",
            Self::ReboundAlias => "rebound-alias",
            Self::StaticLocal => "static-local",
            Self::OwnedLocal => "owned-local",
            Self::SelfPointer => "self-pointer",
            Self::FunctionPtrTarget => "function-ptr-target",
            Self::TrackedResultHolder => "tracked-result-holder",
        }
    }
}

/// Pure decision matching `QCore.MemberStoreRetention.resolvesToRetainedFormal`.
#[cfg(test)]
pub(crate) fn resolves_to_retained_formal(origin: ValueOrigin) -> bool {
    matches!(
        origin,
        ValueOrigin::DirectFormal | ValueOrigin::FormalObjectCast | ValueOrigin::LocalFormalAlias
    )
}

/// The alias/cast resolution vectors shared with
/// `proof/QCore/MemberStoreRetention.lean` (`aliasDecisionVectors`).
#[cfg(test)]
pub(crate) const ALIAS_DECISION_VECTORS: &[(&str, bool)] = &[
    ("direct-formal", true),
    ("formal-object-cast", true),
    ("local-formal-alias", true),
    ("rebound-alias", false),
    ("static-local", false),
    ("owned-local", false),
    ("self-pointer", false),
    ("function-ptr-target", false),
    ("tracked-result-holder", false),
];

/// Maximum local-alias chain length followed when resolving an unrebound
/// automatic local alias back to its source formal.
const MAX_ALIAS_DEPTH: usize = 8;

/// Reader premises 1–3 extended: resolve a stored value expression to the
/// unrebound object-pointer formal `(formal_name, formal_id)` it denotes,
/// either through object-pointer-to-object-pointer conversions (`NoOp` /
/// `BitCast`, e.g. `struct T *` -> `void *` or `(void *)q`) or through a chain
/// of unrebound automatic local aliases (`void *alias = q; F->m = alias;`).
///
/// Fail-closed: destination must be an object-pointer member (`is_pointer_type`,
/// keeping rule 71b's function-pointer target refusal intact) of an unrebound
/// formal `F` (`holder_path`, keeping rule 74a's tracked-result refusal intact);
/// every peeled cast must preserve object-pointer type; every intermediate
/// local must be automatic, uniquely named, and unrebound; and the resolved
/// formal must be distinct from `F`, unrebound, and not a function typedef.
pub(crate) fn resolved_retained_formal(
    function: Option<&Value>,
    place: &Value,
    value: &Value,
    destination: &TypedPlace,
    is_fn_typedef: &dyn Fn(&str) -> bool,
) -> Option<(String, String)> {
    let function = function?;
    let place_bare = strip(place)?;
    if !qual(place_bare).is_some_and(is_pointer_type) {
        return None;
    }
    if holder_path(destination).is_none()
        || destination.decl_kind != "ParmVarDecl"
        || !unrebound(function, &destination.decl)
    {
        return None;
    }
    let mut current = value;
    for _ in 0..=MAX_ALIAS_DEPTH {
        let decl_ref = peel_object_pointer_ref(current)?;
        let ty = qual(decl_ref)?;
        if crate::function_typedef_pointer::names_function_pointer(ty, is_fn_typedef) {
            return None;
        }
        let decl = &decl_ref["referencedDecl"];
        let name = decl["name"].as_str()?;
        let id = decl["id"].as_str()?;
        match decl["kind"].as_str()? {
            "ParmVarDecl" => {
                if id == destination.decl || !unrebound(function, id) {
                    return None;
                }
                return Some((name.to_owned(), id.to_owned()));
            }
            "VarDecl" => {
                if !unrebound(function, id)
                    || !crate::pointer_store::unique_name(function, name, id)
                {
                    return None;
                }
                let var = find_var_decl(function, id)?;
                if !var["storageClass"]
                    .as_str()
                    .is_none_or(|class| matches!(class, "auto" | "register"))
                {
                    return None;
                }
                if var["init"].as_str() != Some("c") {
                    return None;
                }
                let [init] = children(var) else {
                    return None;
                };
                current = init;
            }
            _ => return None,
        }
    }
    None
}

/// Peel parentheses and object-pointer-preserving casts (`LValueToRValue`,
/// `NoOp`, `BitCast`) from `node`, requiring every peeled cast's result type
/// to be an object pointer (`is_pointer_type`) and at least one `LValueToRValue`
/// load, returning the underlying `DeclRefExpr`.
fn peel_object_pointer_ref<'a>(mut node: &'a Value) -> Option<&'a Value> {
    let mut saw_lvalue_to_rvalue = false;
    loop {
        match kind(node) {
            "ParenExpr" => {
                node = children(node).first()?;
            }
            "ImplicitCastExpr" | "CStyleCastExpr" => {
                let cast = node["castKind"].as_str()?;
                if !matches!(cast, "LValueToRValue" | "NoOp" | "BitCast") {
                    return None;
                }
                if !qual(node).is_some_and(is_pointer_type) {
                    return None;
                }
                if cast == "LValueToRValue" {
                    saw_lvalue_to_rvalue = true;
                }
                node = children(node).first()?;
            }
            "DeclRefExpr" => {
                return (saw_lvalue_to_rvalue && qual(node).is_some_and(is_pointer_type))
                    .then_some(node);
            }
            _ => return None,
        }
    }
}

/// Locate the `VarDecl` with declaration id `id` inside `node`.
fn find_var_decl<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if kind(node) == "VarDecl" && node["id"].as_str() == Some(id) {
        return Some(node);
    }
    for child in children(node) {
        if let Some(found) = find_var_decl(child, id) {
            return Some(found);
        }
    }
    None
}

/// Reader premises 1–3: whether the classified store `destination = value`
/// is a rule-70 store (the retained formal's name is `reading.name`).
pub(crate) fn retained_formal(
    function: Option<&Value>,
    destination: &TypedPlace,
    reading: &ValueReading<'_>,
) -> bool {
    let Some(function) = function else {
        return false;
    };
    if reading.class != ValueClass::FormalPointer {
        return false;
    }
    let Some((_, value_id)) = &reading.name else {
        return false;
    };
    holder_path(destination).is_some()
        && destination.decl_kind == "ParmVarDecl"
        && *value_id != destination.decl
        && unrebound(function, &destination.decl)
        && unrebound(function, value_id)
}

/// Premise 1: `F->m[.n…]`, a formal's pointee reached through no pointer but
/// the root; the member names in order.
pub(crate) fn holder_path(destination: &TypedPlace) -> Option<Vec<String>> {
    if destination.root != RootKind::Pointer {
        return None;
    }
    let kinds = destination
        .steps
        .iter()
        .map(|step| step.kind)
        .collect::<Vec<_>>();
    if crate::typed_place::decide(destination.root, &kinds) != PlaceDecision::RootOnly {
        return None;
    }
    let (first, rest) = destination.steps.split_first()?;
    if first.kind != StepKind::Arrow || rest.iter().any(|step| step.kind != StepKind::Dot) {
        return None;
    }
    let fields = destination
        .steps
        .iter()
        .map(|step| step.member.clone())
        .collect::<Vec<_>>();
    fields
        .iter()
        .all(|member| !member.is_empty())
        .then_some(fields)
}

/// Premise 3: the declaration `id` is never written or address-taken in
/// `function`.
pub(crate) fn unrebound(function: &Value, id: &str) -> bool {
    let mut unrebound = true;
    visit(function, &mut |node| {
        let target = match kind(node) {
            "BinaryOperator" if node["opcode"].as_str() == Some("=") => children(node).first(),
            "CompoundAssignOperator" => children(node).first(),
            "UnaryOperator" if matches!(node["opcode"].as_str(), Some("&" | "++" | "--")) => {
                children(node).first()
            }
            _ => None,
        };
        if target.is_some_and(|target| names(target, id)) {
            unrebound = false;
        }
    });
    unrebound
}

/// `node`, through parentheses, is a reference to the declaration `id`.
fn names(mut node: &Value, id: &str) -> bool {
    while kind(node) == "ParenExpr" {
        match children(node).first() {
            Some(inner) => node = inner,
            None => return false,
        }
    }
    kind(node) == "DeclRefExpr" && node["referencedDecl"]["id"].as_str() == Some(id)
}

fn visit(node: &Value, f: &mut impl FnMut(&Value)) {
    f(node);
    for child in children(node) {
        visit(child, f);
    }
}

/// What a body's admitted pointer stores state for its callers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stated {
    pub(crate) retentions: Vec<PathRetention>,
    pub(crate) overwritten: Vec<OverwrittenPath>,
    /// Card **CUSTODY-BREAKAGE-SETTER-HANDOFF**: true iff the body consists
    /// solely of the retained store(s) along a single straight-line acyclic
    /// path with no other instructions, branches, or static publications,
    /// distinct retained formals and places, and every formal participating.
    pub(crate) pure_setter_body: bool,
}

thread_local! {
    /// Set only while [`infer`] validates one body; the summary gate reads it.
    static DERIVING: RefCell<Option<Option<Stated>>> = const { RefCell::new(None) };
}

/// The summary gate's question (rule 10v's `has_pointer_store` relaxed): while
/// [`infer`] validates a body, whether every admitted pointer store of `cfg`
/// is a rule-70 store or a store into a member of a formal (or of a frame
/// record), with at least one rule-70 store. The answer's statement is kept
/// for [`infer`]. Outside [`infer`] it is always `false`.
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

/// Each admitted pointer store of `cfg` as its callers must see it, or
/// `None` when one is not a store rule 70 can state or none retains.
fn statement(cfg: &crate::legacy_c::LegacyCfg, parameters: &[Option<String>]) -> Option<Stated> {
    let index = |name: &str| parameters.iter().position(|p| p.as_deref() == Some(name));
    let mut stated = Stated::default();
    for node in &cfg.nodes {
        let crate::legacy_c::LegacyInstruction::PointerStore { store, .. } = &node.instruction
        else {
            continue;
        };
        // Card CG10-OWNED-OUT-PARAMETER-MEMBER-SLOT (rule 72): a delivered
        // custody is no retention and no overwrite a retention states.
        if store.value == crate::owned_out_member::OWNED_OUT {
            return None;
        }
        // MEMBER-EFFECT-STORES hook (rule 38k): a hand-off states no
        // retention, and its summary is withheld.
        if store.value == crate::member_handoff::HANDOFF {
            return None;
        }
        let Some(root) = index(&store.root) else {
            // A member of this frame's own record object: no caller sees it.
            if store.owner.is_none() && store.value != RETAINED {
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
        if store.value == RETAINED {
            let retained = index(store.name.as_deref()?)?;
            let retention = PathRetention {
                retained,
                root,
                fields: fields.clone(),
            };
            if !stated.retentions.contains(&retention) {
                stated.retentions.push(retention);
            }
        }
        let path = OverwrittenPath { root, fields };
        if !stated.overwritten.contains(&path) {
            stated.overwritten.push(path);
        }
    }
    // A body whose every pointer store is rule 10v's keeps 10v's gate.
    if stated.retentions.is_empty() {
        return None;
    }
    stated.pure_setter_body = is_pure_setter_body(cfg, parameters, &stated);
    Some(stated)
}

/// Card **CUSTODY-BREAKAGE-SETTER-HANDOFF**: whether `cfg` consists solely of
/// the rule-70 retained store(s) along a single acyclic straight-line path
/// from entry to exit, with no other instructions, no branches, no static
/// publications, distinct retained formals, distinct destination paths, and
/// every formal participating in the retained store(s).
fn is_pure_setter_body(
    cfg: &crate::legacy_c::LegacyCfg,
    parameters: &[Option<String>],
    stated: &Stated,
) -> bool {
    if stated.retentions.is_empty()
        || stated.retentions.len() != stated.overwritten.len()
        || !cfg.publications.destinations.is_empty()
    {
        return false;
    }
    let mut retained_params = std::collections::BTreeSet::new();
    let mut places = std::collections::BTreeSet::new();
    let mut participating = std::collections::BTreeSet::new();
    for retention in &stated.retentions {
        if retention.retained == retention.root
            || !retained_params.insert(retention.retained)
            || !places.insert((retention.root, retention.fields.clone()))
        {
            return false;
        }
        participating.insert(retention.root);
        participating.insert(retention.retained);
    }
    if participating.len() != parameters.len() {
        return false;
    }
    for node in &cfg.nodes {
        if node.successors.len() > 1 {
            return false;
        }
        match &node.instruction {
            crate::legacy_c::LegacyInstruction::NoOp => {}
            crate::legacy_c::LegacyInstruction::PointerStore { store, .. }
                if store.value == RETAINED => {}
            _ => return false,
        }
    }
    let mut visited = std::collections::BTreeSet::new();
    let mut current = cfg.entry;
    let mut stores_on_path = 0usize;
    loop {
        if !visited.insert(current) {
            return false;
        }
        let Some(node) = cfg.nodes.get(current) else {
            return false;
        };
        if matches!(
            &node.instruction,
            crate::legacy_c::LegacyInstruction::PointerStore { store, .. }
                if store.value == RETAINED
        ) {
            stores_on_path += 1;
        }
        if node.is_exit {
            return node.successors.is_empty() && stores_on_path == stated.retentions.len();
        }
        match node.successors.as_slice() {
            [next] => current = *next,
            _ => return false,
        }
    }
}

/// The retention summary of `name`: the validated W4 contract of the body
/// with rule 10v's gate relaxed for its rule-70 stores, every formal
/// `Borrowed` and a `None` result, with the stores' retentions and
/// overwritten paths; `None` otherwise (the call stays uncontracted).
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
            .retentions
            .iter()
            .any(|r| r.retained >= contract.parameters.len() || r.root >= contract.parameters.len())
    {
        return None;
    }
    let mut retaining = RetainingContract::custody_only(contract);
    retaining.path_retentions = stated.retentions;
    retaining.overwritten_paths = stated.overwritten;
    retaining.pure_setter_body = stated.pure_setter_body;
    Some(retaining)
}

/// The two-byte punctuators the lexer emits byte by byte, as rule 12t's
/// `merged_punctuators` reads them (the indices below are that reading's).
const PAIRS: [&str; 15] = [
    "->", "==", "!=", "<=", ">=", "++", "--", "+=", "-=", "*=", "/=", "|=", "&=", "^=", "%=",
];

fn merged_with_lines(tokens: &[crate::legacy_c::Token]) -> Vec<(String, usize)> {
    let mut merged = Vec::with_capacity(tokens.len());
    let mut at = 0;
    while at < tokens.len() {
        if let Some(next) = tokens.get(at + 1) {
            let pair = format!("{}{}", tokens[at].text, next.text);
            if tokens[at].text.len() == 1 && next.text.len() == 1 && PAIRS.contains(&pair.as_str())
            {
                merged.push((pair, tokens[at].line));
                at += 2;
                continue;
            }
        }
        merged.push((tokens[at].text.clone(), tokens[at].line));
        at += 1;
    }
    merged
}

/// Neither member path is a prefix of the other.
fn disjoint(a: &[String], b: &[String]) -> bool {
    !a.iter().zip(b).all(|(x, y)| x == y)
}

/// Rule 12t's premise P-HOLDER-PATH-STABLE at a call of a derived retention
/// summary: the bare mentions of `root` in `caller`'s body (indices of the
/// merged body texts) that are the root actual of a call of a derived summary
/// at an overwritten position, where that call is the one being decided
/// (`own`: its callee and line, when that call is the only one there) or
/// every path it overwrites below that position is disjoint from `fields`.
/// Such a call states exactly what it writes below `root`; every other
/// whole mention of `root` keeps the premise's refusal.
pub(crate) fn framed(
    unit: &[crate::legacy_c::Token],
    caller: &str,
    root: &str,
    fields: &[String],
    contracts: &ResourceContracts,
    own: (&str, usize),
) -> std::collections::BTreeSet<usize> {
    let mut framed = std::collections::BTreeSet::new();
    let Some((start, _)) = crate::legacy_c::find_function_body(unit, caller) else {
        return framed;
    };
    let Some(end) = crate::legacy_c::matching(unit, start, "{", "}") else {
        return framed;
    };
    let merged = merged_with_lines(&unit[start + 1..end]);
    let texts = merged.iter().map(|(t, _)| t.as_str()).collect::<Vec<_>>();
    let calls = |at: usize| texts.get(at + 1) == Some(&"(");
    let own_calls = (0..texts.len())
        .filter(|&at| texts[at] == own.0 && calls(at) && merged[at].1 == own.1)
        .collect::<Vec<_>>();
    let own_at = match own_calls.as_slice() {
        [at] => Some(*at),
        _ => None,
    };
    for at in 0..texts.len() {
        if !calls(at) {
            continue;
        }
        let Some(declared) = contracts.retaining_contract(texts[at]) else {
            continue;
        };
        if declared.overwritten_paths.is_empty()
            || crate::neutral_init_summary::is_neutral_init_summary(declared)
        {
            continue;
        }
        let Some(spans) = crate::legacy_c::call_argument_spans(&texts, at) else {
            continue;
        };
        for (position, &(first, last)) in spans.iter().enumerate() {
            if texts.get(first..last) != Some(&[root][..]) {
                continue;
            }
            let mut below = declared
                .overwritten_paths
                .iter()
                .filter(|path| path.root == position)
                .peekable();
            if below.peek().is_none() {
                continue;
            }
            if own_at == Some(at) || below.all(|path| disjoint(&path.fields, fields)) {
                framed.insert(first);
            }
        }
    }
    framed
}

#[cfg(test)]
#[path = "../tests/unit/member_store_retention.rs"]
mod tests;
