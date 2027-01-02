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

//! Card **CALLEE-RETENTION-CLASS1**, stage (b) (gateway rule 12t): the
//! route-G adapter of [`crate::retained_by`]. Five thin hooks, each the
//! identity on every environment that holds no retaining declaration:
//!
//! 1. [`retaining_environment`] (in `build_function_cfg_with`): the parser's
//!    environment, with each retaining declaration the stream names installed
//!    under its minted name ([`crate::retained_by::retained_name`]). The
//!    callee itself stays out of the function map, so every route that knows
//!    nothing of retention sees an uncontracted callee.
//! 2. [`Parser::retaining_call`] (the classifier's uncontracted fallback,
//!    asked before rule 11r's untested refusal): reads each retained pointer
//!    and holder actual as spelled, refuses what no state can decide, and
//!    classifies the call under its custody contract with the operands the
//!    transfer needs.
//! 3. [`apply`] (the transfer of a `ContractCall`, after the container
//!    effect): resets, then each retention decided against the state.
//! 4. [`refuse_release_of_held`] and [`holder_released`] (in
//!    `apply_resource_action`): a release or transfer of a held identity
//!    refuses; a released holder holds nothing.
//! 5. [`report_exit`] (at every exit): a tracked holder still holding
//!    outlives the frame.

use std::collections::BTreeSet;

use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::retained_by::RetentionHolder;

use super::{
    AbstractState, LIVE, LegacyDiagnostic, LegacyDiagnosticKind, LegacyInstruction, Parser, Token,
};
use crate::retained_by::{
    Decision, HeldBy, HeldObject, Holder, PathRoot, Retained, decide, end_holder, exit_description,
    poisoned_exit_description, released_while_held_description, removal_key, remove,
    retained_callee, retained_name, undecided_description,
};

/// The undecided refusal of one retention: the descriptor form
/// ([`crate::retained_by::descriptor_undecided_description`]) when `descriptor`
/// is set, or [`undecided_description`] otherwise. Both are read as named
/// lifetime-review holds when both the retained actual and the holder are
/// spelled (cards FQ-41 and `RETENTION-DESCRIPTOR-UNDECIDED-PENDING`).
fn undecided_refusal(callee: &str, retained: &str, holder: &str, descriptor: bool) -> String {
    if descriptor {
        crate::retained_by::descriptor_undecided_description(callee, retained, holder)
    } else {
        undecided_description(callee, retained, holder)
    }
}

/// A retained pointer's actual, as spelled.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RetainedSpelling {
    /// A string literal.
    Literal,
    /// An unrebound formal of the calling function.
    Formal(String),
    /// Any other plain name.
    Name(String),
    /// Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: `&X->f[->g]` (or
    /// `.`), a pointer to a member (at least one) of the object the plain
    /// name `X` denotes; `true` when `X` is an unrebound formal.
    Interior(String, Vec<String>, bool),
    /// Frame-interior custody (`QCore.FrameInteriorCustody`): `&L`, `L` one
    /// automatic stack object of this function, retained only in another
    /// frame holder of the same function.
    Frame(String),
    /// Card **FQ-13** (`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`): `&G`, `G` an
    /// unshadowed file-scope object of static storage duration (its Clang
    /// declaration), which outlives every holder.
    StaticObject(String),
}

/// A holder's actual, as spelled.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum HolderSpelling {
    /// `&L`, `L` a frame holder of the calling function.
    Frame(String),
    /// A plain name.
    Name(String),
    /// The declaration's `global` holder.
    Global,
    /// Card **REFCOUNT-REFERENCE-RETURNING-DECLARATIONS** (rule 13e) &
    /// Card **U1** (§C04.14.2): the object the call returns, decided against
    /// the call's destination (`nullable: true` for
    /// `resource_retained_by(p, result, nullable)`).
    Result { nullable: bool },
    /// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (rule 12t, USER
    /// DECISION 2026-10-16, "Tracked holder path"): the object at a member
    /// path below an unrebound formal this body names only through member
    /// accesses off the path (`coll->evl`). Anything else spelled through a
    /// member is not a holder this body can name.
    Path(String, Vec<String>),
}

/// The operands of one retaining call, in clause order.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Operands {
    /// `(retained, its spelling, holder, its spelling)`.
    pub retentions: Vec<(RetainedSpelling, String, HolderSpelling, String)>,
    pub forwarded:
        std::collections::BTreeMap<usize, crate::loop_lifetime_summary::ForwardedLifetime>,
    pub resets: Vec<HolderSpelling>,
    /// Card **SLOT-MOVE-AND-INTERIOR-BORROW** (rules 12x, 12z): the slot
    /// operands, applied after the retentions ([`super::slot_move_route`]).
    pub slots: Vec<super::slot_move_route::SlotOperand>,
    /// Card **REFCOUNT-RESOURCE-KIND** (rule 13b): the keeps and drops,
    /// applied after the slots ([`super::reference_route`]).
    pub references: Vec<super::reference_route::ReferenceOperand>,
    /// Card **CG22-CALLBACK-REGISTRY-CONTRACT** (rules 13w, 13x): the
    /// registry operands, applied after the references
    /// ([`super::callback_route`]). `None` for every call whose declaration
    /// carries no registry clause.
    pub callbacks: Option<Box<super::callback_route::Operands>>,
    /// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (rule 12t): each
    /// removal's `(retained, holder)` as spelled, `None` where the actual is
    /// not a spelling a record can be keyed on (the removal drops nothing).
    pub removals: Vec<(Option<RetainedSpelling>, Option<HolderSpelling>)>,
    /// Card **MK-EVENT-DESCRIPTOR-QUANT** (rule 38): the descriptor-cell
    /// operands ([`super::descriptor_cells_route`]); `None` (and not
    /// serialized) for every call whose declaration states no cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<Box<super::descriptor_cells_route::CellOperands>>,
    /// Card **CG10-MEMBER-STORE-RETAINED-BY** (rule 70): each member path a
    /// derived retention summary overwrote, resolved to a path holder of
    /// this function, with its spelling. Empty (and not serialized or
    /// printed) for every call whose declaration overwrote nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overwritten: Vec<(HolderSpelling, String)>,
    /// Cards FQ-34 and `RETENTION-DESCRIPTOR-UNDECIDED-PENDING`: the positions
    /// in `retentions` that retain a descriptor (C04.14 "Retained descriptors"),
    /// whose undecided refusal is
    /// [`crate::retained_by::descriptor_undecided_description`]. Empty (and not
    /// serialized or printed) for every call that retains no descriptor.
    #[serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub descriptors: std::collections::BTreeSet<usize>,
}

/// The derived form, with `callbacks` printed only when present, so every
/// retaining call before card CG22-CALLBACK-REGISTRY-CONTRACT prints (in the
/// parity stream) exactly as it did.
impl std::fmt::Debug for Operands {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("Operands");
        out.field("retentions", &self.retentions)
            .field("resets", &self.resets)
            .field("slots", &self.slots)
            .field("references", &self.references);
        if let Some(callbacks) = &self.callbacks {
            out.field("callbacks", callbacks);
        }
        if !self.forwarded.is_empty() {
            out.field("forwarded_lifetimes", &self.forwarded);
        }
        if !self.removals.is_empty() {
            out.field("removals", &self.removals);
        }
        if let Some(cells) = &self.cells {
            out.field("cells", cells);
        }
        if !self.overwritten.is_empty() {
            out.field("overwritten", &self.overwritten);
        }
        if !self.descriptors.is_empty() {
            out.field("descriptors", &self.descriptors);
        }
        out.finish()
    }
}

/// The environment the parser reads: `contracts` plus the custody contract of
/// every retaining declaration the stream names, under its minted name.
/// `None` when there is nothing to add.
pub(super) fn retaining_environment(
    tokens: &[Token],
    contracts: &ResourceContracts,
) -> Option<ResourceContracts> {
    let mut seen = BTreeSet::new();
    let mut matched_retaining = Vec::new();
    let mut matched_lifetime = Vec::new();
    for token in tokens {
        if !token
            .text
            .bytes()
            .next()
            .is_some_and(|byte| byte == b'_' || byte.is_ascii_alphabetic())
            || !seen.insert(token.text.as_str())
        {
            continue;
        }
        if let Some(declaration) = contracts.retaining_entry(&token.text) {
            matched_retaining.push((token.text.as_str(), declaration));
        }
        if let Some(declaration) = contracts.guarded_retaining_entry(&token.text) {
            matched_retaining.push((token.text.as_str(), declaration));
        }
        if let Some(summary) = contracts.lifetime_summary(&token.text) {
            matched_lifetime.push((token.text.as_str(), summary));
        }
    }
    if matched_retaining.is_empty() && matched_lifetime.is_empty() {
        return None;
    }
    let mut environment = contracts.clone();
    for (name, declaration) in matched_retaining {
        // Card REFCOUNT-RESOURCE-KIND: a keep's alias result is the route's.
        // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: a slot pointee result is the
        // slot's borrowed result.
        environment.insert_contract(
            retained_name(name),
            super::slot_move_forms_route::minted_contract(
                declaration,
                super::reference_route::custody_contract(declaration),
            ),
        );
    }
    for (name, summary) in matched_lifetime {
        environment.insert_contract(retained_name(name), summary.contract.clone());
    }
    Some(environment)
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    chars
        .next()
        .is_some_and(|first| first == '_' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

/// The index of the `)` closing the `(` at `open`.
fn close_of(texts: &[&str], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, text) in texts.iter().enumerate().skip(open) {
        match *text {
            "(" => depth += 1,
            ")" => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn strip<'a>(mut argument: &'a [&'a str]) -> &'a [&'a str] {
    while argument.len() >= 2
        && argument[0] == "("
        && argument[argument.len() - 1] == ")"
        && close_of(argument, 0) == Some(argument.len() - 1)
    {
        argument = &argument[1..argument.len() - 1];
    }
    argument
}

/// Whether `name` is mentioned in `body` only as the declaration of the
/// object and as whole `&name` actuals of calls to retaining callees.
fn only_holder_mentions(body: &[&str], name: &str, contracts: &ResourceContracts) -> bool {
    let mut declarations = 0usize;
    for (index, token) in body.iter().enumerate() {
        if *token != name {
            continue;
        }
        let previous = index.checked_sub(1).map(|at| body[at]);
        let next = body.get(index + 1).copied();
        if matches!(previous, Some("." | "->")) {
            continue;
        }
        // Rule 74e: a whole `&name` actual after an odd run of `&`; `p &&
        // name` is a value, not a holder mention.
        if crate::ampersand_runs::ends_in_address(body, index) && matches!(next, Some("," | ")")) {
            // The enclosing call's callee: the identifier before the nearest
            // unmatched `(` to the left.
            let mut depth = 0usize;
            let mut callee = None;
            for at in (0..index.saturating_sub(1)).rev() {
                match body[at] {
                    ")" => depth += 1,
                    "(" if depth == 0 => {
                        callee = at.checked_sub(1).map(|c| body[c]);
                        break;
                    }
                    "(" => depth -= 1,
                    _ => {}
                }
            }
            // Card SLOT-MOVE-AND-INTERIOR-BORROW: only a callee that retains
            // or resets is a holder position, not one with slot clauses alone.
            if callee.is_some_and(|callee| {
                contracts
                    .retaining_contract(callee)
                    .is_some_and(|rc| rc.retains() || !rc.callbacks.is_empty())
            }) {
                continue;
            }
            return false;
        }
        // The declarator itself: `T name ;` or `T name = …;`.
        if matches!(next, Some(";" | "="))
            && previous.is_some_and(|previous| is_identifier(previous) || previous == "}")
        {
            declarations += 1;
            continue;
        }
        return false;
    }
    declarations == 1
}

/// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (rule 12t, premise
/// `P-HOLDER-PATH-STABLE`): whether `root` names, throughout `body`, only
/// member accesses (`root->f` / `root.f`) and none of them stores into, takes
/// the address of, or steps a member path that is a prefix of `fields`. The
/// path then denotes one object for the whole body: the formal is never
/// copied or rebound, and no call receives it whole or a view of the path.
#[cfg(test)]
fn path_stable(body: &[&str], root: &str, fields: &[String]) -> bool {
    path_stable_with(body, root, fields, &BTreeSet::new())
}

fn path_stable_with(
    body: &[&str],
    root: &str,
    fields: &[String],
    framed: &BTreeSet<usize>,
) -> bool {
    let body = merged_punctuators(body);
    let body = body.iter().map(String::as_str).collect::<Vec<_>>();
    // Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: also catch parenthesised
    // writes of `root` or of a member on the path (`(root) = v`,
    // `(root->f) = v`, `(root->f)++`, `++(root->f)`) and all compound
    // assignment operators (`*=`, `/=`, `%=`, `<<=`, `>>=`).
    let (unfused, offsets) = crate::lexical_nested_assignment::unfused_with_offsets(&body);
    if crate::lexical_nested_assignment::written_in_parentheses(&unfused).contains(root) {
        return false;
    }
    let mut seen = false;
    for (index, token) in body.iter().enumerate() {
        if *token != root {
            continue;
        }
        let previous = index.checked_sub(1).map(|at| body[at]);
        if matches!(previous, Some("." | "->")) {
            continue;
        }
        seen = true;
        // The member chain that follows the mention.
        let mut at = index + 1;
        let mut chain: Vec<&str> = Vec::new();
        while matches!(body.get(at), Some(&"->" | &".")) {
            let Some(name) = body.get(at + 1) else {
                return false;
            };
            chain.push(name);
            at += 2;
        }
        if chain.is_empty() {
            if framed.contains(&index) {
                continue;
            }
            return false;
        }
        let on_path = chain
            .iter()
            .zip(fields)
            .take_while(|(segment, field)| **segment == field.as_str())
            .count();
        // A prefix of the path (or the path itself, or below it) is written,
        // stepped or has its address taken.
        let prefix = on_path == chain.len().min(fields.len()) && on_path > 0;
        let shift_assign = matches!(
            (body.get(at), body.get(at + 1)),
            (Some(&"<"), Some(&"<="))
                | (Some(&">"), Some(&">="))
                | (Some(&"<<"), Some(&"="))
                | (Some(&">>"), Some(&"="))
        );
        let written = matches!(
            body.get(at),
            Some(
                &"=" | &"+="
                    | &"-="
                    | &"*="
                    | &"/="
                    | &"%="
                    | &"++"
                    | &"--"
                    | &"|="
                    | &"&="
                    | &"^="
                    | &"<<="
                    | &">>="
            )
        ) || shift_assign
            || matches!(previous, Some("++" | "--"))
            || crate::lexical_nested_assignment::member_written_around(&unfused, offsets[at - 1]);
        // Rule 74e: an odd run of `&` (`p && root->f` takes no address).
        let address = crate::ampersand_runs::ends_in_address(&body, index);
        if prefix && (written || address) {
            return false;
        }
    }
    seen
}

fn framed_path_stable(
    tokens: &[Token],
    function: &str,
    body: &[&str],
    root: &str,
    fields: &[String],
    contracts: &ResourceContracts,
) -> bool {
    framed_path_stable_with(
        tokens,
        function,
        body,
        root,
        fields,
        contracts,
        &BTreeSet::new(),
    )
}

/// [`framed_path_stable`] with `extra` mentions (indices of the merged body
/// texts) framed besides its own: card CG10-MEMBER-STORE-RETAINED-BY (rule
/// 70) frames a derived retention summary's own root actuals
/// ([`crate::member_store_retention::framed`]); empty everywhere else.
fn framed_path_stable_with(
    tokens: &[Token],
    function: &str,
    body: &[&str],
    root: &str,
    fields: &[String],
    contracts: &ResourceContracts,
    extra: &BTreeSet<usize>,
) -> bool {
    if !crate::loop_lifetime_source::caller_pointer_formal(function, root) {
        return false;
    }
    let merged = merged_punctuators(body);
    let texts = merged.iter().map(String::as_str).collect::<Vec<_>>();
    let (aliases, mut framed) =
        crate::loop_lifetime_source::collector_alias_frame(function, root, &texts, contracts);
    framed.extend(extra.iter().copied());
    for (at, callee) in texts.iter().enumerate() {
        if !is_identifier(callee) || texts.get(at + 1) != Some(&"(") {
            continue;
        }
        let Some(spans) = super::call_argument_spans(&texts, at) else {
            continue;
        };
        if contracts.lifetime_summary(callee).is_none() {
            continue;
        }
        if !contracts.lifetime_imports().contains_key(*callee)
            && !super::callee_scope::has_internal_linkage(tokens, callee)
        {
            continue;
        }
        for (parameter, &(start, end)) in spans.iter().enumerate() {
            if !matches!(texts.get(start..end), Some([name]) if *name == root || aliases.contains(*name))
            {
                continue;
            }
            let Some(close) = close_of(&texts, at + 1) else {
                continue;
            };
            if crate::loop_lifetime_source::holder_frame_at_call(
                function,
                callee,
                root,
                fields,
                &texts[at..=close],
                parameter,
                contracts,
            ) {
                framed.insert(start);
            }
        }
    }
    let canonical = texts
        .iter()
        .enumerate()
        .map(|(i, word)| {
            if aliases.contains(*word)
                && !matches!(i.checked_sub(1).map(|p| texts[p]), Some("." | "->"))
            {
                root
            } else {
                *word
            }
        })
        .collect::<Vec<_>>();
    path_stable_with(&canonical, root, fields, &framed)
}

/// Export a complete body's exact holder preservation reading, bottom up.
/// This carries the existing P-HOLDER-PATH-STABLE member-use premise across
/// a whole-record call; it is never inferred from borrowed custody alone.
pub(crate) fn derive_holder_frames(
    tokens: &[Token],
    function: &str,
    effects: &[crate::loop_lifetime_summary::ForwardedLifetime],
    contracts: &ResourceContracts,
) -> Vec<qcore_schemas::loop_lifetime::HolderFrame> {
    use qcore_schemas::loop_lifetime::{HolderFrame, Root};
    let Some((start, _)) = super::find_function_body(tokens, function) else {
        return vec![];
    };
    let Some(end) = super::matching(tokens, start, "{", "}") else {
        return vec![];
    };
    let body = tokens[start + 1..end]
        .iter()
        .map(|t| t.text.as_str())
        .collect::<Vec<_>>();
    let Ok(source) = crate::typed_access_path::current_lifetime_source(contracts) else {
        return vec![];
    };
    let Some(facts) = source.functions.get(function) else {
        return vec![];
    };
    if !source.open.is_empty()
        || !facts.open.is_empty()
        || !facts.complete_straight_line
        || !facts.stores.is_empty()
        || facts.calls.iter().any(|call| {
            !call.pure_operands
                || (contracts.retaining_contract(&call.callee).is_none()
                    && contracts
                        .lifetime_summary(&call.callee)
                        .is_none_or(|s| s.holder_frames.is_empty()))
        })
    {
        return vec![];
    }
    let mut frames = BTreeSet::new();
    for effect in effects {
        let Root::Formal { index, .. } = &effect.registration.holder.root else {
            continue;
        };
        let fields = &effect.registration.holder.fields;
        if fields.len() != 1 {
            continue;
        }
        let frame = crate::typed_access_path::with_indirect_call_unit(|unit| {
            let ast = unit.function(function)?;
            let parameter = crate::typed_c_ast::children(ast)
                .iter()
                .filter(|p| crate::typed_c_ast::kind(p) == "ParmVarDecl")
                .nth(*index)?;
            let name = parameter["name"].as_str()?;
            let ty = &parameter["type"];
            let text = ty["desugaredQualType"]
                .as_str()
                .or_else(|| ty["qualType"].as_str())?;
            let words = text.split_whitespace().collect::<Vec<_>>();
            let ["struct", record, "*"] = words.as_slice() else {
                return None;
            };
            let member = source.fields.get(&format!("{record}.{}", fields[0]))?;
            if member.contains("volatile")
                || member.contains("_Atomic")
                || !framed_path_stable(tokens, function, &body, name, fields, contracts)
            {
                return None;
            }
            Some(HolderFrame {
                parameter: *index,
                record: (*record).into(),
                fields: fields.clone(),
            })
        })
        .flatten();
        if let Some(frame) = frame {
            frames.insert(frame);
        }
    }
    frames.into_iter().collect()
}

/// The environment as rule 126 reads it: a declared contract in force, never
/// an inferred summary.
struct DeclaredCallees<'a> {
    contracts: &'a ResourceContracts,
    declared: BTreeSet<String>,
}

impl crate::published_result::Callees for DeclaredCallees<'_> {
    fn declared(&self, name: &str) -> Option<&qcore_schemas::contract::ResourceFunctionContract> {
        if !self.declared.contains(name) {
            return None;
        }
        self.contracts.contract(name).or_else(|| {
            self.contracts
                .retaining_contract(name)
                .map(|declaration| &declaration.contract)
        })
    }

    fn publishes(&self, name: &str) -> bool {
        self.contracts
            .retaining_contract(name)
            .is_some_and(|declaration| declaration.published_result.is_some())
    }
}

impl Parser<'_> {
    /// Card O00-CHUNK-BACKEND-CONSTRUCTORS (rule 126): why this body's calls
    /// of `callee` are not admitted, or `None`.
    fn published_result_undecided(
        &self,
        callee: &str,
        published: &qcore_schemas::retained_by::PublishedResult,
    ) -> Option<String> {
        let Some(index) = self.typed_positions_index() else {
            return Some("the function's typed body is not read".into());
        };
        let callees = DeclaredCallees {
            contracts: self.contracts,
            declared: super::descriptor_custody::declared_callees(self.contracts),
        };
        crate::published_result::undecided(&index.function, callee, published, &callees)
    }

    /// Hook (rule 12t): classify a call to a retaining callee, or `None` when
    /// `function` has no retaining declaration.
    pub(super) fn retaining_call(
        &mut self,
        tokens: &[Token],
        texts: &[&str],
        call_index: usize,
        function: &str,
    ) -> Option<LegacyInstruction> {
        let refuse = |this: &Self, description: String| LegacyInstruction::Unknown {
            description,
            writes: this.refused_writes(texts),
        };
        let inferred = self.contracts.lifetime_summary(function).cloned();
        if inferred
            .as_ref()
            .is_some_and(|summary| !summary.removals.is_empty() || !summary.effects.is_empty())
            && !self.contracts.lifetime_imports().contains_key(function)
            && !super::callee_scope::has_internal_linkage(self.tokens, function)
        {
            return Some(refuse(
                self,
                "lifetime transport requires an internal helper or a replayed external home".into(),
            ));
        }
        let mut declaration = if let Some(summary) = &inferred {
            crate::contract_dependencies::relied(function);
            qcore_schemas::retained_by::RetainingContract::custody_only(summary.contract.clone())
        } else if let Some(scoped) = self
            .contracts
            .lifetime_contract(function)
            .filter(|c| {
                c.lifetime
                    .as_ref()
                    .is_some_and(|l| !l.blocks.is_empty() || !l.bindings.is_empty())
            })
            .cloned()
        {
            // Legacy structured-effect prepasses cannot establish body
            // standing under a scoped prerequisite. Keep these declarations
            // hidden and refuse the combined use until that consumer exists.
            let mut unscoped = scoped.clone();
            unscoped.lifetime = None;
            if unscoped
                != qcore_schemas::retained_by::RetainingContract::custody_only(
                    scoped.contract.clone(),
                )
            {
                return Some(refuse(
                    self,
                    "conditional structured effects require a guard-aware body/effect consumer"
                        .into(),
                ));
            }
            let lifetime = scoped
                .lifetime
                .as_ref()
                .expect("lifetime lookup requires a scoped declaration");
            let mut depth = 0usize;
            let end = texts
                .iter()
                .enumerate()
                .skip(call_index + 1)
                .find_map(|(at, text)| {
                    match *text {
                        "(" => depth += 1,
                        ")" => {
                            depth = depth.checked_sub(1)?;
                            if depth == 0 {
                                return Some(at);
                            }
                        }
                        _ => {}
                    }
                    None
                });
            let call_tokens = end
                .and_then(|end| texts.get(call_index..=end))
                .map(|ts| ts.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>());
            let ready = call_tokens
                .ok_or_else(|| "unread call token span".to_owned())
                .and_then(|spelled| {
                    crate::loop_lifetime_source::ready_at_source_call(
                        &self.typed_path_function,
                        function,
                        tokens.get(call_index).map_or(0, |t| t.line),
                        &spelled,
                        lifetime,
                        self.contracts,
                    )
                });
            match ready {
                Ok(members) => {
                    crate::contract_dependencies::lifetime_evidence(
                        &self.typed_path_function,
                        members,
                    );
                    let mut applied = scoped;
                    applied.lifetime = None;
                    applied
                }
                Err(why) => {
                    return Some(LegacyInstruction::Unknown {
                        description: format!(
                            "lifetime-precondition-undischarged: {function}: {why}"
                        ),
                        writes: self.refused_writes(texts),
                    });
                }
            }
        } else {
            self.contracts.retaining_contract(function)?.clone()
        };
        // Card O00-CHUNK-BACKEND-CONSTRUCTORS (rule 126): a result a
        // parameter's member also holds, decided over the whole typed body.
        if let Some(published) = &declaration.published_result
            && let Some(reason) = self.published_result_undecided(function, published)
        {
            return Some(refuse(
                self,
                crate::published_result::undecided_description(function, published, &reason),
            ));
        }
        let Some(spans) = super::call_argument_spans(texts, call_index) else {
            return Some(refuse(self, undecided_description(function, "?", "?")));
        };
        let actual = |index: usize| -> Option<&[&str]> {
            spans
                .get(index)
                .map(|&(start, end)| strip(&texts[start..end]))
        };
        let body = self.function_body_texts();
        let holder = |this: &Self, index: usize| -> Option<(HolderSpelling, String)> {
            let spelled = actual(index)?;
            let text = spelled.join(" ");
            match spelled {
                ["&", name] if is_identifier(name) => {
                    let frame = body
                        .as_deref()
                        .is_some_and(|body| only_holder_mentions(body, name, this.contracts))
                        && this.typed_positions_index().is_some_and(|index| {
                            // Card FRAME-HOLDER-SHADOWED-NAME (rule 74o): the
                            // one automatic object every reference of the
                            // name designates, never a file-scope object a
                            // block-scope holder shadows.
                            super::in_place_custody::one_automatic_object(&index.function, name)
                                && super::in_place_custody::every_reference_is(
                                    &index.function,
                                    name,
                                )
                        });
                    frame.then(|| (HolderSpelling::Frame((*name).to_owned()), text))
                }
                [name] if is_identifier(name) => this
                    .path_holder(spelled, &[], body.as_deref())
                    .or_else(|| Some((HolderSpelling::Name((*name).to_owned()), text))),
                // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: a member
                // path below an unrebound formal of this function.
                _ => this.path_holder(spelled, &[], body.as_deref()),
            }
        };
        let mut operands = Operands {
            retentions: Vec::new(),
            forwarded: Default::default(),
            resets: Vec::new(),
            slots: Vec::new(),
            references: Vec::new(),
            callbacks: None,
            removals: Vec::new(),
            cells: None,
            overwritten: Vec::new(),
            descriptors: Default::default(),
        };
        // Card REFCOUNT-RESOURCE-KIND (rules 13b, 13c): the reference
        // operands, or the refusal of a declaration withdrawn in this unit.
        // Card REFCOUNT-REFERENCE-RETURNING-DECLARATIONS (rule 13d): a
        // returned reference rule 13d withdrew carries no clause, but refuses.
        if !declaration.references.is_empty() || declaration.references_withdrawn {
            let owned = |index: usize| -> Option<Vec<String>> {
                actual(index).map(|words| words.iter().map(|word| (*word).to_owned()).collect())
            };
            match self.reference_operands(function, &declaration, &owned) {
                Ok(references) => operands.references = references,
                Err(description) => return Some(refuse(self, description)),
            }
        }
        // Card CG22-CALLBACK-REGISTRY-CONTRACT (rules 13u-13x): the
        // synchronous invocations and table dispatches, decided here, and the
        // registry operands, or the call's refusal.
        if !declaration.callbacks.is_empty()
            || declaration.callbacks_withdrawn
            || declaration.discriminant.is_some()
            || declaration.arms_withdrawn
            || !declaration.constructed.is_empty()
            || declaration.handoff.is_some()
            || !declaration.member_paths.is_empty()
        {
            let owned = |index: usize| -> Option<Vec<String>> {
                actual(index).map(|words| words.iter().map(|word| (*word).to_owned()).collect())
            };
            let line = tokens.get(call_index).map_or(0, |token| token.line);
            let frame = |name: &str| self.frame_registry_holder(name);
            match self.callback_operands(function, &declaration, line, &owned, &frame) {
                Ok(callbacks) => operands.callbacks = callbacks.map(Box::new),
                Err(description) => return Some(refuse(self, description)),
            }
        }
        // Card OPENSSL-FREE-SESSION-REMOVE-INVOCATION (C04.19 amended, rule
        // 12n): a slot invocation beside a reference drop runs only when the
        // drop is the last, which the call does not decide. What stands
        // there is the candidates' static decision and their
        // `resource_owned(n)` requirements, which hold before the drop
        // whether or not it is the last (folded into the custody contract
        // below, applied before the drop). A candidate's member-path state
        // or a member invocation deferred to the object's constructed state
        // would change or read the dropped object as if the slot had run:
        // the call refuses.
        if let Some(callbacks) = &operands.callbacks
            && operands.references.iter().any(|reference| {
                reference.operation == qcore_schemas::reference_count::ReferenceOperation::Dropped
            })
            && (!callbacks.member_paths.is_empty()
                || !callbacks.member_uses.is_empty()
                || !callbacks.uses.is_empty()
                || callbacks.arms.is_some()
                || callbacks.constructed.is_some()
                || !callbacks.direct_member_paths.is_empty())
        {
            return Some(refuse(
                self,
                crate::callback_contracts::refusal(
                    function,
                    "a callback slot it invokes beside its reference drop runs only at the last \
                     drop, which this call does not decide, and a candidate would change or read \
                     the dropped object",
                    crate::callback_contracts::BESIDE_DROP,
                ),
            ));
        }
        // Card OPENSSL-RELEASED-PARAMETER-SLOTS (C04.19.3 amended, rule 12n;
        // USER DECISION 2026-11-23): a slot invoked through a parameter the
        // declaration releases is read from the object before the release.
        // What stands is each slot's decision over the run's closed set and
        // the candidates' `resource_owned(n)` requirements, folded into the
        // call's custody mode (read before its effects, below). The transfer
        // applies the custody contract, the release included, before the
        // callback route, so a candidate effect the callback route would
        // apply (a member-path state, a member invocation deferred to the
        // object's constructed state, a registry use) would read the object
        // after its release: the call refuses.
        if let Some(callbacks) = &operands.callbacks
            && !released_slot_objects(&declaration).is_empty()
            && (!callbacks.member_paths.is_empty()
                || !callbacks.member_uses.is_empty()
                || !callbacks.uses.is_empty()
                || callbacks.arms.is_some()
                || callbacks.constructed.is_some()
                || !callbacks.direct_member_paths.is_empty())
        {
            return Some(refuse(
                self,
                crate::callback_contracts::refusal(
                    function,
                    "a callback slot it invokes through the parameter it releases is read \
                     before the release, and a candidate would change or read the released \
                     object after it",
                    crate::callback_contracts::BESIDE_RELEASE,
                ),
            ));
        }
        // Card CALLBACK-MEMBER-RELEASED-REQUIREMENT-FOLD (rule 74j): a
        // candidate's `resource_owned(n)` requirement on an actual whose
        // custody mode states no held object (an out or removed parameter)
        // has no mode to be folded into: the call refuses rather than drop
        // it. Every other position folds below, for every clause form.
        if let Some(callbacks) = &operands.callbacks
            && let Some(&index) = callbacks.owned.iter().find_map(|(index, &nullable)| {
                declaration
                    .contract
                    .parameters
                    .get(*index)
                    .and_then(|&mode| crate::callback_contracts::fold_requirement(mode, nullable))
                    .is_none()
                    .then_some(index)
            })
        {
            return Some(refuse(
                self,
                crate::callback_contracts::refusal(
                    function,
                    &format!(
                        "a callback it invokes requires its actual `{}` live, at a position \
                         whose custody mode holds no object to require",
                        actual(index).map_or_else(|| "?".to_owned(), |words| words.join(" "))
                    ),
                    crate::callback_contracts::REQUIREMENT_UNFOLDED,
                ),
            ));
        }
        for retention in &declaration.retentions {
            // Card W43-ABI-ENUM-AND-CONST-PP (rule 12w): a guarded clause a
            // decided actual fails is not in force at this call; a decided
            // success and an undecided actual keep it (the cautious reading).
            if let Some(guard) = retention.guard {
                let decision = super::retention_guard::decide(
                    self.tokens,
                    &self.typed_path_function,
                    actual(guard.parameter),
                    guard,
                );
                if !qcore_schemas::retained_by::RetentionGuard::in_force(decision) {
                    continue;
                }
            }
            // Card RETENTION-NULL-CONSTANT-ACTUAL (rule 12t, amended in
            // place): a null pointer constant designates no object, so
            // nothing is retained, whatever the holder. Card FQ-34: never
            // for a retained descriptor, whose `0` is an open descriptor.
            if !retention.descriptor && null_retention(actual(retention.retained)) {
                continue;
            }
            let retained_text = actual(retention.retained).map(|a| a.join(" "));
            let retained = if retention.descriptor {
                self.descriptor_spelling(actual(retention.retained))
            } else {
                self.retained_spelling(actual(retention.retained))
                    .or_else(|| self.static_object_spelling(actual(retention.retained)))
            };
            // Card CG25-THREAD-KEY-SETTER-PLACE: when a retaining declaration
            // carries a by-value `thread_key` use position (`pthread_setspecific`)
            // and the call names a tracked automatic key `k` of this function,
            // the key's lifetime is tracked by this frame (it must be deleted
            // before exit or it leaks), so a `global` retention is held by `k`'s
            // tracked site rather than `global`. Untracked keys (static or
            // formal) keep `HolderSpelling::Global`.
            let tracked_key =
                declaration
                    .contract
                    .parameter_kinds
                    .iter()
                    .find_map(|(position, kind)| {
                        (*kind == qcore_schemas::contract::ResourceKind::ThreadKey
                            && matches!(
                                declaration.contract.parameters.get(*position),
                                Some(qcore_schemas::contract::ResourceParameterMode::Borrowed)
                            ))
                        .then(|| actual(*position))
                        .flatten()
                        .and_then(|argument| match super::strip_parentheses(argument) {
                            [name] if is_identifier(name) => Some(*name),
                            _ => None,
                        })
                        .filter(|name| {
                            self.in_place_names.kind(name)
                                == Some(qcore_schemas::contract::ResourceKind::ThreadKey)
                                && self.automatic_key(name)
                        })
                    });
            let held = match retention.holder {
                RetentionHolder::Global => match tracked_key {
                    Some(key) => Some((HolderSpelling::Name(key.to_owned()), key.to_owned())),
                    None => Some((HolderSpelling::Global, "global".to_owned())),
                },
                RetentionHolder::Result { nullable } => {
                    Some((HolderSpelling::Result { nullable }, "result".to_owned()))
                }
                RetentionHolder::Parameter { index } => holder(self, index),
            };
            let holder_text = match retention.holder {
                RetentionHolder::Parameter { index } => actual(index).map(|a| a.join(" ")),
                RetentionHolder::Global => Some(tracked_key.unwrap_or("global").to_owned()),
                RetentionHolder::Result { .. } => Some("the returned object".to_owned()),
            }
            .unwrap_or_else(|| "?".to_owned());
            // Card R130-INSTANCE-TRAIT (§C04.23.4, rule 12t): a retention a
            // custody trait's registration states names its owner, list and
            // slot, so the trace of what keeps the pointer survives into
            // every refusal and record description. The decision is the
            // ordinary one against the owner as holder.
            let holder_text = match &declaration.registration {
                Some(registration)
                    if retention.holder
                        == (RetentionHolder::Parameter {
                            index: registration.owner,
                        }) =>
                {
                    crate::retained_by::registration_holder_description(
                        &holder_text,
                        &registration.trait_name,
                        &registration.list,
                        registration.slot_of(retention.retained).unwrap_or("?"),
                    )
                }
                _ => holder_text,
            };
            let retained_text = retained_text.unwrap_or_else(|| "?".to_owned());
            match (retained, held) {
                // A static `P` outlives every holder; a non-static one in the
                // program-lifetime holder is undecided whatever the state says.
                // A frame object (`&L`) may only be retained by another frame
                // holder in the same function frame.
                (Some(RetainedSpelling::Frame(container)), Some((HolderSpelling::Frame(h), _))) => {
                    operands.retentions.push((
                        RetainedSpelling::Frame(container),
                        retained_text,
                        HolderSpelling::Frame(h),
                        holder_text,
                    ));
                }
                (Some(RetainedSpelling::Frame(_)), _) => {
                    let description = undecided_refusal(
                        function,
                        &retained_text,
                        &holder_text,
                        retention.descriptor,
                    );
                    // Card FQ-41: an accepted review discharges it.
                    if crate::retained_by::review_accepted(&description) {
                        continue;
                    }
                    return Some(refuse(self, description));
                }
                (Some(retained), Some((held, _)))
                    if held != HolderSpelling::Global
                        || matches!(
                            retained,
                            RetainedSpelling::Literal | RetainedSpelling::StaticObject(_)
                        ) =>
                {
                    if retention.descriptor {
                        operands.descriptors.insert(operands.retentions.len());
                    }
                    operands
                        .retentions
                        .push((retained, retained_text, held, holder_text));
                }
                _ => {
                    let description = undecided_refusal(
                        function,
                        &retained_text,
                        &holder_text,
                        retention.descriptor,
                    );
                    // Card FQ-41: an accepted review discharges it.
                    if crate::retained_by::review_accepted(&description) {
                        continue;
                    }
                    return Some(refuse(self, description));
                }
            }
        }
        if self.contracts.retaining().values().any(|d| {
            d.lifetime
                .as_ref()
                .is_some_and(|l| !l.registered.is_empty())
        }) {
            for (index, (retained, _, holder, _)) in operands.retentions.iter().enumerate() {
                if let (
                    RetainedSpelling::Interior(root, interior, true),
                    HolderSpelling::Path(holder_root, holder_fields),
                ) = (retained, holder)
                    && root == holder_root
                    && let Some(proof) = crate::loop_lifetime_source::forwarding_at_source_call(
                        &self.typed_path_function,
                        function,
                        tokens.get(call_index).map_or(0, |t| t.line),
                        root,
                        interior,
                        holder_fields,
                        self.contracts,
                    )
                {
                    operands.forwarded.insert(index, proof);
                }
            }
        }
        if let Some(summary) = &inferred {
            for effect in &summary.effects {
                let crate::loop_lifetime_summary::Root::Formal { index, .. } =
                    &effect.registration.object.root
                else {
                    return Some(refuse(self, "lifetime-precondition-undischarged: inferred effect has no exact formal root".into()));
                };
                let Some(RetainedSpelling::Formal(root)) = self.retained_spelling(actual(*index))
                else {
                    return Some(refuse(self, "lifetime-precondition-undischarged: inferred effect actual is not an exact caller formal".into()));
                };
                if !body.as_deref().is_some_and(|body| {
                    framed_path_stable(
                        self.tokens,
                        &self.typed_path_function,
                        body,
                        &root,
                        &effect.registration.holder.fields,
                        self.contracts,
                    )
                }) {
                    return Some(refuse(self, "lifetime-precondition-undischarged: outgoing holder has no complete caller preservation frame".into()));
                }
                let Some(proof) = crate::loop_lifetime_source::substitute_forwarded_call(
                    &self.typed_path_function,
                    function,
                    tokens.get(call_index).map_or(0, |t| t.line),
                    &root,
                    effect,
                    self.contracts,
                ) else {
                    return Some(refuse(self, "lifetime-precondition-undischarged: inferred effect home, actual or source identity is unresolved".into()));
                };
                let position = operands.retentions.len();
                operands.retentions.push((
                    RetainedSpelling::Interior(
                        root.clone(),
                        proof.registration.object.fields.clone(),
                        true,
                    ),
                    format!("{}.{}", root, proof.registration.object.fields.join(".")),
                    HolderSpelling::Path(root.clone(), proof.registration.holder.fields.clone()),
                    format!("{}.{}", root, proof.registration.holder.fields.join(".")),
                ));
                operands.forwarded.insert(position, proof);
            }
        }
        // Card CG10-MEMBER-STORE-RETAINED-BY (rule 70): a derived retention
        // summary frames its own root actuals at this call.
        let derived_call = (!declaration.overwritten_paths.is_empty()).then(|| {
            (
                function,
                tokens.get(call_index).map_or(0, |token| token.line),
            )
        });
        // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION (rule 12t): a
        // retention whose declared holder is a path below a formal: the
        // actual at that formal followed by the path's members.
        for retention in &declaration.path_retentions {
            if null_retention(actual(retention.retained)) {
                continue;
            }
            let retained_text =
                actual(retention.retained).map_or_else(|| "?".to_owned(), |a| a.join(" "));
            let root = actual(retention.root);
            let holder_text = root.map_or_else(
                || "?".to_owned(),
                |a| format!("{}->{}", a.join(" "), retention.fields.join("->")),
            );
            let retained = self
                .retained_spelling(actual(retention.retained))
                .or_else(|| self.static_object_spelling(actual(retention.retained)));
            let held = root.and_then(|root| {
                self.path_holder_at(root, &retention.fields, body.as_deref(), derived_call)
            });
            match (retained, held) {
                (Some(retained), Some((held, _))) => {
                    operands
                        .retentions
                        .push((retained, retained_text, held, holder_text));
                }
                _ => {
                    let description = undecided_description(function, &retained_text, &holder_text);
                    // Card FQ-41: an accepted review discharges it.
                    if crate::retained_by::review_accepted(&description) {
                        continue;
                    }
                    return Some(refuse(self, description));
                }
            }
        }
        // Card R134-4 (rule 116): a neutral-init summary overwrites members of
        // an unrebound formal with neutral constants and applies ONLY when the
        // caller passes `&local` of a single automatic local aggregate. Any
        // other actual falls through to the uncontracted refusal (preserving
        // rule 10v's gate byte-for-byte).
        if crate::neutral_init_summary::is_neutral_init_summary(&declaration) {
            for path in &declaration.overwritten_paths {
                let root = actual(path.root);
                let holder_text = root.map_or_else(
                    || "?".to_owned(),
                    |a| format!("{}->{}", a.join(" "), path.fields.join("->")),
                );
                let frame = match root {
                    Some(["&", name]) if is_identifier(name) => self
                        .typed_positions_index()
                        .is_some_and(|index| {
                            super::in_place_custody::one_automatic_object(&index.function, name)
                                && super::in_place_custody::every_reference_is(
                                    &index.function,
                                    name,
                                )
                        })
                        .then(|| HolderSpelling::Frame((*name).to_owned())),
                    _ => None,
                };
                let held = frame?;
                operands.overwritten.push((held, holder_text));
            }
        } else {
            // Card CG10-MEMBER-STORE-RETAINED-BY (rule 70): every member path a
            // derived retention summary overwrote must be a path holder of this
            // function (its own unrebound formal, P-HOLDER-PATH-STABLE), whatever
            // the body stored there; otherwise the call refuses.
            for path in &declaration.overwritten_paths {
                let root = actual(path.root);
                let holder_text = root.map_or_else(
                    || "?".to_owned(),
                    |a| format!("{}->{}", a.join(" "), path.fields.join("->")),
                );
                match root.and_then(|root| {
                    self.path_holder_at(root, &path.fields, body.as_deref(), derived_call)
                }) {
                    Some((held, _)) => operands.overwritten.push((held, holder_text)),
                    None => {
                        return Some(refuse(
                            self,
                            crate::member_store_retention::overwrite_description(
                                function,
                                &holder_text,
                            ),
                        ));
                    }
                }
            }
        }
        if let Some(summary) = &inferred {
            // Registration-only and removal-only summaries are separate
            // admitted classes. The latter preserve source order verbatim.
            declaration.removals = summary.removals.clone();
        }
        // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION (rule 12t, USER
        // DECISION 2026-10-16, "R3: quant state"): each removal, never a
        // refusal. Card RETENTION-UNMATCHED-REMOVAL-POISONS: an actual no
        // record can be keyed on (`None`) drops nothing but poisons what it
        // may name ([`apply`]).
        for removal in &declaration.removals {
            let retained = self.retained_spelling(actual(removal.retained));
            let held = holder(self, removal.holder).map(|(held, _)| held);
            operands.removals.push((retained, held));
        }
        // Card MK-EVENT-DESCRIPTOR-QUANT (rule 38): the cell operands; a
        // guarded removal moves under the cells' guard.
        if !declaration.descriptor_cells.is_empty() {
            let guarded = if declaration.descriptor_cells.guarded_removal {
                std::mem::take(&mut operands.removals)
            } else {
                Vec::new()
            };
            let line = tokens.get(call_index).map_or(0, |token| token.line) as u64;
            let identity = ((line << 20) | (call_index as u64 & 0xf_ffff)) << 4;
            let owned = |index: usize| -> Option<Vec<String>> {
                actual(index).map(|words| words.iter().map(|word| (*word).to_owned()).collect())
            };
            let root = |words: &[&str]| self.retained_spelling(Some(words));
            let formal = |name: &str| self.caller_formals.contains(name);
            let pointee = |index: usize| {
                super::descriptor_cells_route::actual_pointee(
                    &self.typed_path_function,
                    function,
                    index,
                )
            };
            let mut cells = super::descriptor_cells_route::operands(
                &declaration.descriptor_cells,
                guarded,
                identity,
                &owned,
                &root,
                &formal,
                &pointee,
            );
            // Card MK-EVENT-CELL-CROSS-FUNCTION (rule 38c): the actuals'
            // records with a declared cell protocol.
            let actuals = (0..declaration.contract.parameters.len())
                .filter_map(owned)
                .collect::<Vec<_>>();
            cells.protocols = self.cell_operand_protocols(&actuals);
            // Card CELL-GUARD-RESULT-RANGE-CHECKED (rule 38e): a status
            // witness reads its callee's derived result set while in force.
            if cells.witness.is_some_and(|guard| !guard.is_validity()) {
                cells.result_range = self.contracts.result_range_in_force(function).cloned();
            }
            // Card CELL-RESULT-SET-ALIGNMENT (USER DECISIONS 2026-11-04, Q1 (a)
            // and Q3 (α)): each slot creation's pin-derived written set
            // (`FUNCTION#SLOT` in the route's table) while in force; a creation
            // into a cell with a declared live set reads it.
            if !cells.protocols.is_empty() {
                cells.written_sets = declaration
                    .descriptor_cells
                    .states
                    .iter()
                    .filter(|state| {
                        matches!(
                            state.value,
                            qcore_schemas::descriptor_cell::CellValue::Fresh
                        )
                    })
                    .map(|state| {
                        // Card CELL-RESULT-SET-WRITTEN-SET-DERIVATION: the
                        // written set of the one class the `#fresh` state
                        // holds in (`when #result == C`); a state under
                        // `!= C`, or under every return, reads none.
                        use qcore_schemas::descriptor_cell::WitnessGuard;
                        let class = match state.guard {
                            Some(WitnessGuard::Zero) => 0,
                            Some(WitnessGuard::Sentinel) => -1,
                            _ => return None,
                        };
                        match &state.place {
                            qcore_schemas::descriptor_cell::CellPlace::Slot { parameter } => self
                                .contracts
                                .result_range_in_force(
                                    &qcore_schemas::result_range::written_set_key(
                                        function, *parameter, 0, class,
                                    ),
                                )
                                .map(|fact| fact.intervals.clone()),
                            _ => None,
                        }
                    })
                    .collect();
                if cells.written_sets.iter().all(Option::is_none) {
                    cells.written_sets.clear();
                }
            }
            operands.cells = Some(Box::new(cells));
        }
        for &reset in &declaration.resets {
            // A reset of a holder this body cannot name forgets nothing it
            // recorded, which is the identity: it keeps the borrowed reading.
            if let Some((held, _)) = holder(self, reset) {
                operands.resets.push(held);
            }
        }
        // Card SLOT-MOVE-AND-INTERIOR-BORROW (rules 12x, 12z): the slot
        // operands, or the call's refusal.
        if !declaration.slot_moves.is_empty() || !declaration.derived_outs.is_empty() {
            let owned = |index: usize| -> Option<Vec<String>> {
                actual(index).map(|words| words.iter().map(|word| (*word).to_owned()).collect())
            };
            match self.slot_operands(function, &declaration, &owned, body.as_deref()) {
                Ok(slots) => operands.slots = slots,
                Err(description) => return Some(refuse(self, description)),
            }
        }
        // Classify the call under its custody contract, then name the callee.
        let mut rewritten = tokens.to_vec();
        rewritten[call_index].text = retained_name(function);
        let mut instruction = self.classify_simple(&rewritten);
        match &mut instruction {
            LegacyInstruction::ContractCall {
                function: called,
                retention,
                contract,
                destination,
                ..
            } => {
                // Card CFL-SDS-PRINTF-SLOT-MOVE-FORMS: the slot pointee
                // result's use, or the call's refusal.
                if let Err(description) = super::slot_move_forms_route::result_name(
                    function,
                    &mut operands.slots,
                    texts,
                    call_index,
                    destination.as_deref(),
                    &declaration,
                ) {
                    return Some(refuse(self, description));
                }
                function.clone_into(called);
                // Card CG22-CALLBACK-REGISTRY-CONTRACT (rule 13u): a callback
                // that requires a caller's actual live puts the requirement
                // on the call's own position.
                // Card OPENSSL-RELEASED-PARAMETER-SLOTS: a release already
                // requires the object held (or null where nullable); a
                // candidate requiring it non-null strengthens the release,
                // read before it. Card CALLBACK-MEMBER-RELEASED-REQUIREMENT-FOLD
                // (rule 74j): the same at every position holding an object
                // (owned, consumed, released, stored) and for every clause
                // form, not only a slot object; an out or removed position
                // refused above.
                if let Some(callbacks) = &operands.callbacks {
                    for (&index, &nullable) in &callbacks.owned {
                        if let Some(mode) = contract.parameters.get_mut(index)
                            && let Some(folded) =
                                crate::callback_contracts::fold_requirement(*mode, nullable)
                        {
                            *mode = folded;
                        }
                    }
                }
                *retention = Some(Box::new(operands));
            }
            LegacyInstruction::Unknown { description, .. } => {
                *description = description.replace(&retained_name(function), function);
            }
            _ => {}
        }
        // Card REFCOUNT-RESOURCE-KIND (rule 13b): the site a keep may mint.
        self.reserve_reference_site(&mut instruction);
        Some(instruction)
    }

    /// A retained pointer's actual, as spelled (rule 12t), or `None` for a
    /// spelling no record can be keyed on.
    pub(super) fn retained_spelling(&self, actual: Option<&[&str]>) -> Option<RetainedSpelling> {
        match actual {
            // The lexer collapses a string literal to this placeholder
            // (premise P-RETAINED-LITERAL: at a pointer position it is a
            // string literal, since a character literal there is an
            // integer-to-pointer conversion Clang rejects by default).
            Some(["__qcore_literal__"]) => Some(RetainedSpelling::Literal),
            // Card REFCOUNT-REFERENCE-RETURNING-DECLARATIONS (rule 13e,
            // P-RETAINED-PREDEFINED): `__func__` is a static array (C11
            // 6.4.2.2p1) and `__FUNCTION__`, `__PRETTY_FUNCTION__` are its GNU
            // spellings, which Clang lexes as keywords.
            Some([name]) if crate::retained_by::PREDEFINED_IDENTIFIERS.contains(name) => {
                Some(RetainedSpelling::Literal)
            }
            // Card NAME-KEYED-HOLDER-SHADOWING (rule 86): a caller's object
            // only where the formal is one declaration.
            Some([name]) if is_identifier(name) => Some(if self.one_declaration_formal(name) {
                RetainedSpelling::Formal((*name).to_owned())
            } else {
                crate::loop_lifetime_source::immutable_holder_alias(
                    &self.typed_path_function,
                    name,
                    self.contracts,
                )
                .filter(|(_, fields)| fields.is_empty())
                .map(|(formal, _)| RetainedSpelling::Formal(formal))
                .unwrap_or_else(|| RetainedSpelling::Name((*name).to_owned()))
            }),
            // Frame-interior custody: `&L` where `L` is one automatic object
            // of this function (`one_automatic_object` + `every_reference_is`).
            Some(["&", root]) if is_identifier(root) => self
                .typed_positions_index()
                .is_some_and(|index| {
                    super::in_place_custody::one_automatic_object(&index.function, root)
                        && super::in_place_custody::every_reference_is(&index.function, root)
                })
                .then(|| RetainedSpelling::Frame((*root).to_owned())),
            // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: `&X->f[->g]`.
            Some(["&", root, rest @ ..]) if is_identifier(root) => member_chain(rest)
                .filter(|fields| !fields.is_empty())
                .map(|fields| {
                    let root = crate::loop_lifetime_source::immutable_holder_alias(
                        &self.typed_path_function,
                        root,
                        self.contracts,
                    )
                    .filter(|(_, alias)| alias.is_empty())
                    .map(|(formal, _)| formal)
                    .unwrap_or_else(|| (*root).to_owned());
                    let caller = self.one_declaration_formal(root.as_str());
                    RetainedSpelling::Interior(root, fields, caller)
                }),
            _ => None,
        }
    }

    /// Card **FQ-34** (`OPENSSL-DESCRIPTOR-RETENTION`, rule 12t, amended in
    /// place): a retained descriptor's actual, read as a descriptor name
    /// only ([`crate::retention_descriptor::descriptor_name`]): an unrebound
    /// formal declared once (the caller's descriptor, unless this body holds
    /// custody of it) or any other plain name (one tracked live identity, or
    /// undecided). No literal, null constant, static object, frame object or
    /// interior is read: every other spelling is undecided.
    fn descriptor_spelling(&self, actual: Option<&[&str]>) -> Option<RetainedSpelling> {
        let name = crate::retention_descriptor::descriptor_name(actual?)?;
        Some(if self.one_declaration_formal(name) {
            RetainedSpelling::Formal(name.to_owned())
        } else {
            RetainedSpelling::Name(name.to_owned())
        })
    }

    /// Card **FQ-13** (`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`, rule 12t,
    /// amended in place): a retained `&NAME` (matched parentheses erased)
    /// whose Clang declaration in this function is a file-scope object of
    /// static storage duration, never a local, a formal, a member, a cast or
    /// a thread-local object. Consulted only where [`Self::retained_spelling`]
    /// reads nothing, so every spelling it reads is decided as before.
    fn static_object_spelling(&self, actual: Option<&[&str]>) -> Option<RetainedSpelling> {
        let name = crate::retained_by::static_object_address(actual?)?;
        let index = self.typed_positions_index()?;
        let class = crate::retention_static_object::address_declaration(
            &index.function,
            &index.static_object_declarations,
            &index.thread_local_declarations,
            name,
        );
        (class.retained() == Retained::Static)
            .then(|| RetainedSpelling::StaticObject(name.to_owned()))
    }

    /// Card **FB-EVENT-LOOP-RETENTION-AND-REGISTRATION** (rule 12t): the
    /// holder `root` (an actual) followed by the declared members `fields`,
    /// when the whole is a member path below an unrebound formal of this
    /// function that the body names only through member accesses off the
    /// path (`path_stable`); `None` otherwise.
    fn path_holder(
        &self,
        root: &[&str],
        fields: &[String],
        body: Option<&[&str]>,
    ) -> Option<(HolderSpelling, String)> {
        self.path_holder_at(root, fields, body, None)
    }

    /// [`Self::path_holder`] for a call of a derived retention summary
    /// (card CG10-MEMBER-STORE-RETAINED-BY, rule 70): `own` is the call's
    /// callee and line, whose root actuals rule 70 frames
    /// ([`crate::member_store_retention::framed`]); `None` is
    /// [`Self::path_holder`].
    fn path_holder_at(
        &self,
        root: &[&str],
        fields: &[String],
        body: Option<&[&str]>,
        own: Option<(&str, usize)>,
    ) -> Option<(HolderSpelling, String)> {
        let (name, chain) = match root {
            [name, rest @ ..] if is_identifier(name) => ((*name).to_owned(), member_chain(rest)?),
            _ => return None,
        };
        let (name, mut chain) = if !self.caller_formals.contains(name.as_str()) {
            let (formal, alias) = crate::loop_lifetime_source::immutable_holder_alias(
                &self.typed_path_function,
                &name,
                self.contracts,
            )?;
            if !alias.is_empty() && !chain.is_empty() {
                return None;
            }
            let mut combined = alias;
            combined.extend(chain);
            (formal, combined)
        } else {
            (name, chain)
        };
        chain.extend(fields.iter().cloned());
        let extra = own.map_or_else(BTreeSet::new, |own| {
            crate::member_store_retention::framed(
                self.tokens,
                &self.typed_path_function,
                &name,
                &chain,
                self.contracts,
                own,
            )
        });
        // Card NAME-KEYED-HOLDER-SHADOWING (rule 86): the root is also one
        // declaration, besides the path census.
        if chain.is_empty()
            || !self.one_declaration_formal(name.as_str())
            || !body.is_some_and(|body| {
                framed_path_stable_with(
                    self.tokens,
                    &self.typed_path_function,
                    body,
                    &name,
                    &chain,
                    self.contracts,
                    &extra,
                )
            })
        {
            return None;
        }
        let text = format!("{name}->{}", chain.join("->"));
        Some((HolderSpelling::Path(name, chain), text))
    }

    /// The calling function's body, as texts, between its braces.
    fn function_body_texts(&self) -> Option<Vec<&str>> {
        let (start, _) = super::find_function_body(self.tokens, &self.typed_path_function)?;
        let end = super::matching(self.tokens, start, "{", "}")?;
        Some(
            self.tokens[start + 1..end]
                .iter()
                .map(|token| token.text.as_str())
                .collect(),
        )
    }
}

/// `-> f -> g` (or `.`) as member names, `None` for anything else; empty for
/// no tokens.
/// Card **OPENSSL-RELEASED-PARAMETER-SLOTS** (C04.19.3, rule 12n): the
/// positions of `declaration`'s slot invocations whose object it releases
/// (`resource_released`), read before the release.
fn released_slot_objects(
    declaration: &qcore_schemas::retained_by::RetainingContract,
) -> BTreeSet<usize> {
    declaration
        .callbacks
        .iter()
        .filter_map(|clause| match clause {
            qcore_schemas::callback::CallbackClause::MemberInvoked {
                object: qcore_schemas::callback::MemberObject::Parameter { index },
                slot: true,
                ..
            } if matches!(
                declaration.contract.parameters.get(*index),
                Some(qcore_schemas::contract::ResourceParameterMode::Released { .. })
            ) =>
            {
                Some(*index)
            }
            _ => None,
        })
        .collect()
}

fn member_chain(tokens: &[&str]) -> Option<Vec<String>> {
    let tokens = merged_punctuators(tokens);
    let tokens = tokens.iter().map(String::as_str).collect::<Vec<_>>();
    let mut fields = Vec::new();
    let mut rest = tokens.as_slice();
    while let [access, name, tail @ ..] = rest {
        if !matches!(*access, "->" | ".") || !is_identifier(name) {
            return None;
        }
        fields.push((*name).to_owned());
        rest = tail;
    }
    rest.is_empty().then_some(fields)
}

/// `words` with every two-byte punctuator the lexer emits byte by byte
/// (`-` `>`, `=` `=`, `+` `+`, `+` `=`, …) read as one token.
fn merged_punctuators(words: &[&str]) -> Vec<String> {
    const PAIRS: [&str; 15] = [
        "->", "==", "!=", "<=", ">=", "++", "--", "+=", "-=", "*=", "/=", "|=", "&=", "^=", "%=",
    ];
    let mut merged = Vec::with_capacity(words.len());
    let mut at = 0;
    while at < words.len() {
        if let Some(next) = words.get(at + 1) {
            let pair = format!("{}{next}", words[at]);
            if words[at].len() == 1 && next.len() == 1 && PAIRS.contains(&pair.as_str()) {
                merged.push(pair);
                at += 2;
                continue;
            }
        }
        merged.push(words[at].to_owned());
        at += 1;
    }
    merged
}

/// The one known live identity `name` denotes, if it denotes exactly one.
pub(super) fn tracked(state: &AbstractState, name: &str) -> Option<usize> {
    let pointer = state.pointers.get(name)?;
    if pointer.unknown || pointer.may_be_null || !pointer.derivation.is_identity() {
        return None;
    }
    let [site] = pointer.targets.iter().copied().collect::<Vec<_>>()[..] else {
        return None;
    };
    (state.resources.get(&site).copied().unwrap_or(0) & LIVE != 0
        && !state.unresolved_effect_sites.contains(&site))
    .then_some(site)
}

/// Card U1 (§C04.14.2 nullable-result retention): the one live identity a
/// call's plain destination denotes, permitting `may_be_null` for a
/// `resource_return_owned(nullable)` result. The retention record attaches to
/// that site and is dropped by `remove_null_site` on the `result == NULL`
/// branch; any path that does not prove `result == NULL` keeps the record
/// active (fail-closed).
fn tracked_result(state: &AbstractState, name: &str) -> Option<usize> {
    let pointer = state.pointers.get(name)?;
    if pointer.unknown || !pointer.derivation.is_identity() {
        return None;
    }
    let [site] = pointer.targets.iter().copied().collect::<Vec<_>>()[..] else {
        return None;
    };
    (state.resources.get(&site).copied().unwrap_or(0) & LIVE != 0
        && !state.unresolved_effect_sites.contains(&site))
    .then_some(site)
}

pub(super) fn holder_class(
    state: &AbstractState,
    holder: &HolderSpelling,
    destination: Option<&str>,
) -> Holder {
    match holder {
        HolderSpelling::Frame(name) => Holder::Frame(name.clone()),
        HolderSpelling::Global => Holder::Global,
        HolderSpelling::Name(name) => tracked(state, name).map_or(Holder::Foreign, Holder::Tracked),
        // Card REFCOUNT-REFERENCE-RETURNING-DECLARATIONS (rule 13e) &
        // Card U1 (§C04.14.2 nullable-result retention): the returned object
        // is the one live identity (non-null or nullable) the call bound its
        // plain destination to; any other destination is undecided.
        HolderSpelling::Result { nullable } => destination
            .filter(|place| crate::may_alias::place_root(place) == Some(*place))
            .and_then(|place| {
                if *nullable {
                    tracked_result(state, place)
                } else {
                    tracked(state, place)
                }
            })
            .map_or(Holder::Foreign, Holder::Tracked),
        // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: an unbound formal
        // (one this body holds no custody of) roots a path holder.
        HolderSpelling::Path(root, fields) => {
            if state.pointers.contains_key(root) {
                Holder::Foreign
            } else {
                Holder::Path(PathRoot::Formal(root.clone()), fields.clone())
            }
        }
    }
}

/// Card **RETENTION-NULL-CONSTANT-ACTUAL** (rule 12t): whether a retained
/// actual is a null pointer constant, which rule 12t's table decides outright
/// (`Retained::Nothing`): the call records nothing and refuses nothing for
/// it. Every other actual is read as before.
fn null_retention(actual: Option<&[&str]>) -> bool {
    actual.is_some_and(crate::retained_by::null_pointer_constant)
        && decide(&Retained::Nothing, &Holder::Foreign) == Decision::Outlives
}

pub(super) fn retained_class(state: &AbstractState, retained: &RetainedSpelling) -> Retained {
    match retained {
        RetainedSpelling::Literal | RetainedSpelling::StaticObject(_) => Retained::Static,
        RetainedSpelling::Formal(name) => match state.pointers.get(name) {
            // Bound: a formal the body was handed custody of (a W4 entry) is
            // tracked like any identity.
            Some(_) => tracked(state, name).map_or(Retained::Other, Retained::Tracked),
            None => Retained::CallerObject(name.clone()),
        },
        RetainedSpelling::Name(name) => {
            tracked(state, name).map_or(Retained::Other, Retained::Tracked)
        }
        RetainedSpelling::Frame(_) => Retained::Other,
        // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION: an interior of a
        // caller's object is that object's member; of a tracked identity, its
        // member; anything else is undecided.
        RetainedSpelling::Interior(root, fields, formal) => {
            match retained_class(
                state,
                &if *formal {
                    RetainedSpelling::Formal(root.clone())
                } else {
                    RetainedSpelling::Name(root.clone())
                },
            ) {
                Retained::CallerObject(name) => {
                    Retained::CallerObject(format!("{name}.{}", fields.join(".")))
                }
                Retained::Tracked(site) => Retained::TrackedInterior(site, fields.clone()),
                _ => Retained::Other,
            }
        }
    }
}

/// Hook (rule 12t): the call's resets, then each retention decided against
/// `state`.
pub(super) fn apply(
    function: &str,
    line: usize,
    called: &str,
    operands: &Operands,
    destination: Option<&str>,
    state: &mut AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    // Card RETENTION-UNMATCHED-REMOVAL-POISONS: a reset holder holds
    // nothing any more, poisoned records included.
    for reset in &operands.resets {
        let by = match holder_class(state, reset, destination) {
            Holder::Frame(name) => HeldBy::Frame(name),
            Holder::Tracked(site) => HeldBy::Site(site),
            Holder::Path(root, fields) => HeldBy::Path(root, fields),
            Holder::Global | Holder::Foreign => continue,
        };
        end_holder(&mut state.retained, &mut state.poisoned, &by);
    }
    // Card FB-EVENT-LOOP-RETENTION-AND-REGISTRATION (rule 12t), corrected by
    // card RETENTION-UNMATCHED-REMOVAL-POISONS: a removal drops exactly the
    // unpoisoned record it names, and poisons every other record whose object
    // it may name; an actual no record keys on is an undecided side, which
    // names more, never less.
    for (retained, holder) in &operands.removals {
        apply_removal(state, retained.as_ref(), holder.as_ref(), destination);
    }
    // Card CG10-MEMBER-STORE-RETAINED-BY (rule 70) and Card R134-4 (rule 116):
    // an overwritten path whose root this body tracks (holds custody of, or
    // bound) is refused, and a binding of a place rooted at it that carries a
    // target or is unknown would be dropped by the overwrite (rule 10v's
    // premise 3): the call refuses. Otherwise every binding of a place rooted
    // there is forgotten (rule 10v's event 2).
    for (holder, holder_text) in &operands.overwritten {
        match holder {
            HolderSpelling::Frame(name) => {
                let carried = state.pointers.contains_key(name.as_str())
                    || state.pointers.iter().any(|(place, pointer)| {
                        super::pointer_store_flow::rooted_at(place, name)
                            && (!pointer.targets.is_empty() || pointer.unknown)
                    })
                    || state
                        .retained
                        .iter()
                        .any(|(_, by)| matches!(by, HeldBy::Frame(held) if held == name))
                    || state
                        .registries
                        .contains_key(&super::callback_route::RegistryKey::Frame(name.clone()))
                    || state
                        .status_witnesses
                        .values()
                        .any(|(_, storage)| storage == name)
                    || state.cells.entries().any(|(key, _)| {
                        key.name == *name || super::pointer_store_flow::rooted_at(&key.name, name)
                    });
                if crate::neutral_init_summary::decide_call(
                    crate::neutral_init_summary::ActualClass::UntrackedAggregate,
                    carried,
                ) == crate::neutral_init_summary::CallDecision::Admit
                {
                    state
                        .pointers
                        .retain(|place, _| !super::pointer_store_flow::rooted_at(place, name));
                } else {
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line,
                        kind: LegacyDiagnosticKind::Unsupported {
                            description: crate::neutral_init_summary::overwrite_description(
                                retained_callee(called).unwrap_or(called),
                                holder_text,
                            ),
                        },
                    });
                    state.unmodeled = true;
                }
            }
            _ => {
                let root = match holder {
                    HolderSpelling::Path(root, _) => Some(root.as_str()),
                    _ => None,
                };
                let carried = root.is_some_and(|root| {
                    state.pointers.iter().any(|(place, pointer)| {
                        super::pointer_store_flow::rooted_at(place, root)
                            && (!pointer.targets.is_empty() || pointer.unknown)
                    })
                });
                if let (Some(root), false) = (root, carried) {
                    state
                        .pointers
                        .retain(|place, _| !super::pointer_store_flow::rooted_at(place, root));
                }
                if carried || !matches!(holder_class(state, holder, destination), Holder::Path(..))
                {
                    diagnostics.insert(LegacyDiagnostic {
                        function: function.to_owned(),
                        line,
                        kind: LegacyDiagnosticKind::Unsupported {
                            description: crate::member_store_retention::overwrite_description(
                                retained_callee(called).unwrap_or(called),
                                holder_text,
                            ),
                        },
                    });
                    state.unmodeled = true;
                }
            }
        }
    }
    for (index, (retained, retained_text, holder, holder_text)) in
        operands.retentions.iter().enumerate()
    {
        if let (RetainedSpelling::Frame(container), HolderSpelling::Frame(holder_name)) =
            (retained, holder)
        {
            state.registry_retained_frame.insert(
                super::callback_route::RegistryKey::Frame(holder_name.clone()),
                container.clone(),
            );
            continue;
        }
        match decide(
            &retained_class(state, retained),
            &holder_class(state, holder, destination),
        ) {
            Decision::Outlives => {}
            Decision::Record(object, by) => {
                let record = (object, by);
                // A new origin cannot inherit a proof left by an ended or
                // previously proven registration with the same spelling.
                state.forwarded_lifetimes.remove(&record);
                if operands
                    .forwarded
                    .get(&index)
                    .is_some_and(|proof| proof.registration.poisoned)
                {
                    state.poisoned.insert(record.clone());
                }
                if let Some(proof) = operands.forwarded.get(&index)
                    && matches!(&record, (HeldObject::Name(_), HeldBy::Path(..)))
                {
                    state
                        .forwarded_lifetimes
                        .insert(record.clone(), proof.clone());
                }
                state.retained.insert(record);
            }
            Decision::Undecided => {
                let description = undecided_refusal(
                    retained_callee(called).unwrap_or(called),
                    retained_text,
                    holder_text,
                    operands.descriptors.contains(&index),
                );
                // Card FQ-41: an accepted review discharges it (no record).
                if crate::retained_by::review_accepted(&description) {
                    continue;
                }
                diagnostics.insert(LegacyDiagnostic {
                    function: function.to_owned(),
                    line,
                    kind: LegacyDiagnosticKind::Unsupported { description },
                });
                state.unmodeled = true;
            }
        }
    }
    // Card SLOT-MOVE-AND-INTERIOR-BORROW (rules 12x, 12z).
    if !operands.slots.is_empty() {
        super::slot_move_route::apply(
            function,
            line,
            retained_callee(called).unwrap_or(called),
            destination,
            &operands.slots,
            state,
            diagnostics,
        );
    }
    // Card MK-EVENT-DESCRIPTOR-QUANT (rule 38): the descriptor cells.
    if let Some(cells) = &operands.cells {
        super::descriptor_cells_route::apply(
            function,
            line,
            retained_callee(called).unwrap_or(called),
            cells,
            state,
            diagnostics,
        );
    }
}

/// Card **RETENTION-UNMATCHED-REMOVAL-POISONS** (rule 12t): one removal over
/// the path's records, each side decided against `state` (`None`: an actual
/// no record keys on, which names more, never less). Card
/// MK-EVENT-DESCRIPTOR-QUANT (rule 38) asks it for a guarded removal, with an
/// undecided holder when the guard is undecided.
pub(super) fn apply_removal(
    state: &mut AbstractState,
    retained: Option<&RetainedSpelling>,
    holder: Option<&HolderSpelling>,
    destination: Option<&str>,
) {
    let object = retained.map_or(Retained::Other, |retained| retained_class(state, retained));
    let holder = holder.map_or(Holder::Foreign, |holder| {
        holder_class(state, holder, destination)
    });
    let key = removal_key(&object, &holder);
    remove(&mut state.retained, &mut state.poisoned, &key);
}

/// Hook (rule 12t): a release or transfer of `site` while a holder retains
/// it refuses. `true` when it refused.
pub(super) fn refuse_release_of_held(
    function: &str,
    line: usize,
    source: &str,
    site: usize,
    state: &AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) -> bool {
    let held = state
        .retained
        .iter()
        .any(|(object, _)| object.site() == Some(site));
    if held {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: released_while_held_description(source),
            },
        });
    }
    held
}

/// Hook (rule 12t): a released holder holds nothing any more.
pub(super) fn holder_released(state: &mut AbstractState, site: usize) {
    // Card RETENTION-UNMATCHED-REMOVAL-POISONS: a released (destroyed) loop
    // ends every record it held, poisoned ones included.
    holder_ended(state, &HeldBy::Site(site));
}

/// Card **RETENTION-UNMATCHED-REMOVAL-POISONS** (rule 12t): a holder that
/// ends (released, destroyed, a registry's drop) holds nothing any more.
pub(super) fn holder_ended(state: &mut AbstractState, by: &HeldBy) {
    if !state.retained.is_empty() {
        end_holder(&mut state.retained, &mut state.poisoned, by);
    }
}

/// Hook (rule 12t, amended by card CB-4-VTABLE-EXIT-RELEASE): the tracked
/// identities whose leak this exit withholds, because a path holder still
/// retains them and [`report_exit`] refuses that record at the same exit
/// ([`crate::retained_by::exit_withholds_leak`]). The row is then `Unknown`
/// for the refusal, never `Safe` and never an accused leak.
pub(super) fn exit_withheld_sites(state: &AbstractState) -> BTreeSet<usize> {
    state
        .retained
        .iter()
        .filter_map(|record @ (object, by)| {
            let proven = state.forwarded_lifetimes.contains_key(record);
            match object {
                HeldObject::Site(site)
                    if crate::retained_by::exit_withholds_leak(object, by, proven) =>
                {
                    Some(*site)
                }
                _ => None,
            }
        })
        .collect()
}

/// Hook (rule 12t): at an exit, a tracked holder still holding outlives the
/// frame; a frame holder dies here.
pub(super) fn report_exit(
    function: &str,
    line: usize,
    state: &AbstractState,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    for record @ (object, by) in &state.retained {
        if matches!(by, HeldBy::Site(_) | HeldBy::Path(..))
            && !state.forwarded_lifetimes.contains_key(record)
        {
            let name = match object {
                HeldObject::Name(name) => name.clone(),
                HeldObject::Site(_) | HeldObject::SiteInterior(..) => {
                    "a pointer this body tracks".to_owned()
                }
            };
            // Card RETENTION-UNMATCHED-REMOVAL-POISONS: a poisoned record
            // names why no removal ended it.
            let description = if state.poisoned.contains(record) {
                poisoned_exit_description(&name)
            } else {
                exit_description(&name)
            };
            diagnostics.insert(LegacyDiagnostic {
                function: function.to_owned(),
                line,
                kind: LegacyDiagnosticKind::Unsupported { description },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{member_chain, path_stable};

    fn words(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    #[test]
    fn a_path_is_stable_only_where_its_formal_is_read_through_members_off_it() {
        let fields = ["evl".to_owned()];
        // Split punctuators, as the lexer emits them.
        let stable = words("{ ev_add ( coll - > evl , & coll - > event ) ; coll - > id = 1 ; }");
        assert!(path_stable(&stable, "coll", &fields));
        for unstable in [
            "{ coll - > evl = other ; }",
            "{ ev_touch ( coll ) ; }",
            "{ p = coll ; }",
            "{ peek ( & coll - > evl ) ; }",
            "{ coll - > evl + + ; }",
            // A write below the path is read cautiously as a write of it.
            "{ coll - > evl - > n = 1 ; }",
            "{ }",
        ] {
            assert!(
                !path_stable(&words(unstable), "coll", &fields),
                "{unstable}"
            );
        }
    }

    /// Card FQ75-MEMBER-PATH-ADJACENCY-WRITE-READERS: parenthesised writes and
    /// compound assignments (`*=`, `/=`, `%=`, `<<=`, `>>=`) are refused, while
    /// plain reads stay admitted.
    #[test]
    fn path_stability_refuses_parenthesised_and_compound_writes() {
        let fields = ["evl".to_owned()];
        for stable in [
            "{ if ( coll - > evl ) { use ( coll - > evl ) ; } }",
            "{ ev_add ( ( coll - > evl ) , & coll - > event ) ; }",
            "{ if ( ( coll - > evl ) > = 1 ) use ( coll - > evl ) ; }",
            "{ x = ( coll - > evl ) - - 1 ; }",
        ] {
            assert!(path_stable(&words(stable), "coll", &fields), "{stable}");
        }
        for unstable in [
            "{ ( coll - > evl ) = other ; }",
            "{ ( ( coll - > evl ) ) = other ; }",
            "{ ( coll - > evl ) + + ; }",
            "{ + + ( coll - > evl ) ; }",
            "{ ( coll - > evl ) + = 1 ; }",
            "{ ( coll - > evl ) < < = 1 ; }",
            "{ if ( c ) ( coll - > evl ) + + ; }",
            "{ coll - > evl * = 2 ; }",
            "{ coll - > evl / = 2 ; }",
            "{ coll - > evl % = 2 ; }",
            "{ coll - > evl < < = 1 ; }",
            "{ coll - > evl > > = 1 ; }",
            "{ coll -> evl <<= 1 ; }",
            "{ coll -> evl >>= 1 ; }",
            "{ ( coll ) = other ; coll - > evl ; }",
        ] {
            assert!(
                !path_stable(&words(unstable), "coll", &fields),
                "{unstable}"
            );
        }
    }

    #[test]
    fn member_chains_read_both_spellings_of_the_arrow() {
        assert_eq!(
            member_chain(&["-", ">", "a", ".", "b"]),
            Some(vec!["a".to_owned(), "b".to_owned()])
        );
        assert_eq!(member_chain(&["->", "a"]), Some(vec!["a".to_owned()]));
        assert_eq!(member_chain(&["[", "0", "]"]), None);
    }
}

#[cfg(test)]
mod forwarding_tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    fn record(field: &str) -> crate::retained_by::Record {
        (
            HeldObject::Name(format!("coll.{field}")),
            HeldBy::Path(
                crate::retained_by::PathRoot::Formal("coll".into()),
                vec!["evl".into()],
            ),
        )
    }
    fn proof() -> crate::loop_lifetime_summary::ForwardedLifetime {
        use crate::loop_lifetime_summary::{ForwardedLifetime, Path, Registration, Root};
        ForwardedLifetime {
            host: "host".into(),
            premise: "declared exact protocol".into(),
            registration: Registration {
                object: Path {
                    root: Root::Formal {
                        scope: "source-config:f".into(),
                        index: 0,
                    },
                    fields: vec!["event".into()],
                },
                holder: Path {
                    root: Root::Formal {
                        scope: "source-config:f".into(),
                        index: 0,
                    },
                    fields: vec!["evl".into()],
                },
                poisoned: false,
            },
        }
    }
    fn proven() -> AbstractState {
        AbstractState {
            retained: BTreeSet::from([record("event")]),
            forwarded_lifetimes: BTreeMap::from([(record("event"), proof())]),
            ..Default::default()
        }
    }
    #[test]
    fn forwarding_join_needs_proof_on_every_arm_where_the_record_is_present() {
        let mut joined = proven();
        let unproved = AbstractState {
            retained: BTreeSet::from([record("event")]),
            ..Default::default()
        };
        joined.join(&unproved, &BTreeSet::new());
        assert!(joined.forwarded_lifetimes.is_empty());
        let mut diagnostics = BTreeSet::new();
        report_exit("f", 1, &joined, &mut diagnostics);
        assert_eq!(diagnostics.len(), 1);
        let mut absent = proven();
        absent.join(&AbstractState::default(), &BTreeSet::new());
        assert_eq!(absent.forwarded_lifetimes.len(), 1);
    }
    #[test]
    fn one_interior_protocol_cannot_waive_another_interior_of_the_same_root() {
        let mut state = proven();
        state.retained.insert(record("other_event"));
        let mut diagnostics = BTreeSet::new();
        report_exit("f", 1, &state, &mut diagnostics);
        assert_eq!(diagnostics.len(), 1);
        assert!(format!("{diagnostics:?}").contains("other_event"));
    }
    #[test]
    fn ending_and_reregistering_cannot_reuse_stale_forwarding_evidence() {
        let mut state = proven();
        holder_ended(
            &mut state,
            &HeldBy::Path(
                crate::retained_by::PathRoot::Formal("coll".into()),
                vec!["evl".into()],
            ),
        );
        assert!(state.retained.is_empty());
        let operands = Operands {
            retentions: vec![(
                RetainedSpelling::Interior("coll".into(), vec!["event".into()], true),
                "coll.event".into(),
                HolderSpelling::Path("coll".into(), vec!["evl".into()]),
                "coll.evl".into(),
            )],
            forwarded: BTreeMap::new(),
            resets: Vec::new(),
            slots: Vec::new(),
            references: Vec::new(),
            callbacks: None,
            removals: Vec::new(),
            cells: None,
            overwritten: Vec::new(),
            descriptors: Default::default(),
        };
        let mut diagnostics = BTreeSet::new();
        apply("f", 1, "add", &operands, None, &mut state, &mut diagnostics);
        assert!(state.forwarded_lifetimes.is_empty());
        report_exit("f", 2, &state, &mut diagnostics);
        assert_eq!(diagnostics.len(), 1);
    }
}
