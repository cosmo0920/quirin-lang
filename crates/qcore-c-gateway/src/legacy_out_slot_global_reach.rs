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

//! Card **FQ-30 / OUT-SLOT-CALL-GLOBAL-REACH** (gateway rule 11ra, amending
//! rule 11r(8)): a call whose callee may write a non-automatic object
//! poisons every bound out slot, even when no actual reaches.
//!
//! # Why
//!
//! Rule 11r(8) reads only a call's actuals. In
//! `static char *g; static void reset(void) { g = 0; }
//! int r(char **buf) { … *buf = data; reset(); return 0; }` no actual of
//! `reset()` reaches, so the slot kept its binding; but a caller may pass
//! `&g` (or the address of any object a file-scope pointer leads to), and
//! `reset` then overwrites the slot: `data` leaks and the caller reads null.
//! The out slot is caller memory, and a callee reaches caller memory not only
//! through its actuals but through every non-automatic object it names.
//!
//! # The decision
//!
//! Every function a call names (its direct callee, and every function
//! designator anywhere in the call's expression, a callback included) is
//! classified ([`Callee`]):
//!
//! * **bodiless**: the unit holds no body for it. Its reach is the stated
//!   premise P-BORROW-FRAME for out slots (stated in rule 11ra, not proved,
//!   not yet listed among the rows' assumptions): called with no
//!   actual that may designate caller memory, it writes no caller object and
//!   returns no pointer through which one may be written;
//! * **global-free**: the unit holds exactly one body for it, and every
//!   function that body reaches through direct calls and function
//!   designators (transitively, each with exactly one body or none) mentions
//!   only its own automatic objects (formals and non-`static`, non-`extern`
//!   locals), reads the value of a non-automatic object whose type holds no
//!   pointer, record or union, and makes no indirect call ([`Mention`]);
//! * anything else **reaches**: a body naming a non-automatic object any other
//!   way (a write, an address, a member, a pointer read), an indirect call, a
//!   function with more than one body in the unit, and a call the AST does
//!   not read at all.
//!
//! A bound slot is kept across a call only when no actual reaches
//! (rule 11r(8)'s reading, unchanged) **and** every function the call names
//! is bodiless or global-free ([`keeps`]). Otherwise it is poisoned exactly
//! as rule 11r(8) poisons it: `Ambiguous` at the exits it reaches, the row
//! back to its uncontracted reading, nothing accused.
//!
//! The Lean model is `QCore.OutSlotCallGlobalReach`, bound by the
//! single-source vectors `tests/vectors/out_slot_call_global_reach.vectors.json`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::typed_access_path::IndirectCallUnit;

/// The premise a row resting on this reading lists among its assumptions.
pub(crate) const PREMISE: &str = "P-BORROW-FRAME for out slots: a bodiless callee called with \
    no actual that may designate caller memory writes no caller object and returns no pointer \
    through which one may be written";

/// The rule the premise is carried under.
pub(crate) const RULE: &str = "11ra";

thread_local! {
    static OBSERVING: RefCell<Vec<bool>> = const { RefCell::new(Vec::new()) };
}

/// Run `work` while observing whether any accepted summary validation rested
/// on `P-BORROW-FRAME` for out slots.
pub(crate) fn observing<R>(work: impl FnOnce() -> R) -> (R, bool) {
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            OBSERVING.with(|stack| {
                stack.borrow_mut().pop();
            });
        }
    }
    OBSERVING.with(|stack| {
        stack.borrow_mut().push(false);
    });
    let pop = Pop;
    let result = work();
    let used = OBSERVING.with(|stack| stack.borrow().last().copied().unwrap_or(false));
    drop(pop);
    (result, used)
}

/// Whether `summary` relied on `P-BORROW-FRAME` for out slots.
pub(crate) fn used_in(summary: &crate::legacy_c::LegacyFunctionSummary) -> bool {
    summary
        .rule_obligations
        .premises
        .iter()
        .any(|carriage| carriage.rule == RULE && carriage.name == PREMISE)
}

/// Note that an accepted summary validation `summary` rested on
/// `P-BORROW-FRAME` for out slots, if its `rule_obligations` carry it.
pub(crate) fn note_validated(summary: &crate::legacy_c::LegacyFunctionSummary) {
    if !used_in(summary) {
        return;
    }
    OBSERVING.with(|stack| {
        if let Some(used) = stack.borrow_mut().last_mut() {
            *used = true;
        }
    });
}

/// How one function a call names may reach caller memory outside the call's
/// actuals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Callee {
    /// No body in the unit: premise P-BORROW-FRAME for out slots.
    Bodiless,
    /// Exactly one body, which reaches only automatic objects and
    /// pointer-free reads of non-automatic ones, transitively.
    GlobalFree,
    /// A body (or one it reaches) that names a non-automatic object some
    /// other way.
    Reaching,
    /// An indirect call: no body is read.
    Indirect,
    /// More than one body in the unit: no unique reading.
    Ambiguous,
    /// No AST for the call at all.
    Unread,
}

/// Whether a callee's own reach is excluded (bodiless under the premise, or
/// read global-free).
pub(crate) fn callee_excluded(callee: Callee) -> bool {
    matches!(callee, Callee::Bodiless | Callee::GlobalFree)
}

/// Rule 11ra: a bound slot is kept across a call only when no actual reaches
/// and every function the call names is excluded.
pub(crate) fn keeps(actual_reaches: bool, callees: &[Callee]) -> bool {
    !actual_reaches && callees.iter().copied().all(callee_excluded)
}

/// Whether keeping a bound slot across a call rests on `P-BORROW-FRAME` for
/// out slots: the call keeps the slot and names a bodiless function (directly
/// or through a global-free body's closure).
pub(crate) fn rests_on_borrow_frame(actual_reaches: bool, callees: &[Callee]) -> bool {
    keeps(actual_reaches, callees) && callees.contains(&Callee::Bodiless)
}

/// One mention a function body makes, as the reading classifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mention {
    /// A formal or an automatic local of the body.
    Automatic,
    /// The value of a non-automatic object whose type holds no pointer,
    /// record or union (an lvalue-to-rvalue read).
    PointerFreeStaticRead,
    /// Any other mention of a non-automatic object: a write, an address, a
    /// member or element, a pointer read.
    StaticOther,
    /// A call whose callee is not a named function.
    IndirectCall,
}

/// Whether a body's mention leaves it global-free.
pub(crate) fn mention_excluded(mention: Mention) -> bool {
    matches!(mention, Mention::Automatic | Mention::PointerFreeStaticRead)
}

/// What one body says about itself: whether every mention is excluded, and
/// the functions it names.
struct Body {
    own_free: bool,
    names: BTreeSet<String>,
}

/// The unit's reading, memoised per analysis.
pub(crate) struct Reader<'a, 'u> {
    unit: &'a IndirectCallUnit<'u>,
    bodies: BTreeMap<String, Option<Body>>,
    /// `(class, reaches_bodiless)`: `reaches_bodiless` is `true` for a
    /// bodiless function and for a global-free body whose closure visits at
    /// least one bodiless function.
    classified: BTreeMap<String, (Callee, bool)>,
}

impl<'a, 'u> Reader<'a, 'u> {
    pub(crate) fn new(unit: &'a IndirectCallUnit<'u>) -> Self {
        Self {
            unit,
            bodies: BTreeMap::new(),
            classified: BTreeMap::new(),
        }
    }

    /// The classes of every function `call` (a `CallExpr`) names, and
    /// [`Callee::Indirect`] for every indirect call inside it. A global-free
    /// body whose closure reaches a bodiless function also contributes
    /// [`Callee::Bodiless`] so [`rests_on_borrow_frame`] sees the premise.
    pub(crate) fn call_callees(&mut self, call: &Value) -> Vec<Callee> {
        let mut names = BTreeSet::new();
        let mut indirect = false;
        names_in(call, &mut names, &mut indirect);
        let mut found = Vec::with_capacity(names.len());
        for name in &names {
            let (class, reaches_bodiless) = self.classify(name);
            found.push(class);
            if class == Callee::GlobalFree && reaches_bodiless {
                found.push(Callee::Bodiless);
            }
        }
        if indirect {
            found.push(Callee::Indirect);
        }
        found
    }

    /// The class of the function `name` and whether its closure reaches a
    /// bodiless function.
    fn classify(&mut self, name: &str) -> (Callee, bool) {
        if let Some(found) = self.classified.get(name) {
            return *found;
        }
        let found = match self.unit.bodies(name) {
            0 => (Callee::Bodiless, true),
            1 => self.closure(name),
            _ => (Callee::Ambiguous, false),
        };
        self.classified.insert(name.to_owned(), found);
        found
    }

    /// Every function reachable from `root`'s body (each read once): the
    /// root is global-free only when every reachable body is. Also reports
    /// whether the closure visited any bodiless function.
    fn closure(&mut self, root: &str) -> (Callee, bool) {
        let mut seen = BTreeSet::from([root.to_owned()]);
        let mut pending = vec![root.to_owned()];
        let mut saw_bodiless = false;
        while let Some(name) = pending.pop() {
            match self.unit.bodies(&name) {
                0 => {
                    saw_bodiless = true;
                    continue;
                }
                1 => {}
                _ => return (Callee::Reaching, false),
            }
            let Some(body) = self.body(&name) else {
                return (Callee::Reaching, false);
            };
            if !body.own_free {
                return (Callee::Reaching, false);
            }
            for next in &body.names {
                if seen.insert(next.clone()) {
                    pending.push(next.clone());
                }
            }
        }
        (Callee::GlobalFree, saw_bodiless)
    }

    fn body(&mut self, name: &str) -> Option<&Body> {
        if !self.bodies.contains_key(name) {
            let read = self.unit.function(name).map(read_body);
            self.bodies.insert(name.to_owned(), read);
        }
        self.bodies.get(name)?.as_ref()
    }
}

/// The functions an expression names and whether it holds an indirect call.
fn names_in(node: &Value, names: &mut BTreeSet<String>, indirect: &mut bool) {
    match node["kind"].as_str() {
        Some("DeclRefExpr") if node["referencedDecl"]["kind"].as_str() == Some("FunctionDecl") => {
            if let Some(name) = node["referencedDecl"]["name"].as_str() {
                names.insert(name.to_owned());
            }
        }
        Some("CallExpr") if direct_callee(node).is_none() => *indirect = true,
        _ => {}
    }
    if let Some(children) = node["inner"].as_array() {
        for child in children {
            names_in(child, names, indirect);
        }
    }
}

/// The directly named callee of a call (`f(…)`, `(f)(…)`).
fn direct_callee(call: &Value) -> Option<&str> {
    let mut node = call["inner"].get(0)?;
    while matches!(
        node["kind"].as_str(),
        Some("ImplicitCastExpr" | "ParenExpr")
    ) {
        node = node["inner"].get(0)?;
    }
    (node["kind"].as_str()? == "DeclRefExpr"
        && node["referencedDecl"]["kind"].as_str()? == "FunctionDecl")
        .then(|| node["referencedDecl"]["name"].as_str())
        .flatten()
}

/// Automatic variable IDs of `function`: every `ParmVarDecl` and every
/// `VarDecl` whose `storageClass` is neither `"static"` nor `"extern"`.
pub(super) fn automatic_ids(function: &Value) -> BTreeSet<String> {
    let mut automatic = BTreeSet::new();
    walk(function, &mut |node| {
        let kind = node["kind"].as_str();
        if (kind == Some("ParmVarDecl")
            || (kind == Some("VarDecl")
                && !matches!(node["storageClass"].as_str(), Some("static" | "extern"))))
            && let Some(id) = node["id"].as_str()
        {
            automatic.insert(id.to_owned());
        }
    });
    automatic
}

/// Classify a single `DeclRefExpr` referencing a `VarDecl`, or `None` for any
/// other AST node.
pub(super) fn classify_decl_ref(
    node: &Value,
    parent: Option<&Value>,
    automatic: &BTreeSet<String>,
) -> Option<Mention> {
    if node["kind"].as_str() == Some("DeclRefExpr")
        && node["referencedDecl"]["kind"].as_str() == Some("VarDecl")
    {
        let id = node["referencedDecl"]["id"].as_str();
        let mention = if id.is_some_and(|id| automatic.contains(id)) {
            Mention::Automatic
        } else if parent.is_some_and(|parent| {
            parent["kind"].as_str() == Some("ImplicitCastExpr")
                && parent["castKind"].as_str() == Some("LValueToRValue")
        }) && pointer_free(node)
        {
            Mention::PointerFreeStaticRead
        } else {
            Mention::StaticOther
        };
        return Some(mention);
    }
    None
}

/// Read one function body: its automatic objects, then every mention.
fn read_body(function: &Value) -> Body {
    let automatic = automatic_ids(function);
    let mut own_free = true;
    let mut names = BTreeSet::new();
    let mut indirect = false;
    mentions(function, None, &automatic, &mut |mention| {
        own_free &= mention_excluded(mention);
    });
    names_in(function, &mut names, &mut indirect);
    if indirect {
        own_free &= mention_excluded(Mention::IndirectCall);
    }
    Body { own_free, names }
}

/// Classify every variable mention under `node`; `parent` is the node
/// holding it.
fn mentions(
    node: &Value,
    parent: Option<&Value>,
    automatic: &BTreeSet<String>,
    visit: &mut dyn FnMut(Mention),
) {
    if let Some(mention) = classify_decl_ref(node, parent, automatic) {
        visit(mention);
    }
    if let Some(children) = node["inner"].as_array() {
        for child in children {
            mentions(child, Some(node), automatic, visit);
        }
    }
}

/// A node whose type (Clang's desugared spelling) holds no pointer, record,
/// union, function, array, `volatile` or `_Atomic`.
fn pointer_free(node: &Value) -> bool {
    crate::typed_access_path::qual(node).is_some_and(|text| {
        !text.contains('*')
            && !text.contains('(')
            && !text.contains('[')
            && !text
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|word| matches!(word, "struct" | "union" | "volatile" | "_Atomic"))
    })
}

fn walk<'a>(node: &'a Value, visit: &mut impl FnMut(&'a Value)) {
    visit(node);
    if let Some(children) = node["inner"].as_array() {
        for child in children {
            walk(child, visit);
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_out_slot_global_reach.rs"]
mod tests;
