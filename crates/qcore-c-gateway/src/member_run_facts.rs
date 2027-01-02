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

//! Card **OP-APP-RK-CALLBACKS-VIA-POLL-CB** (gateway rule 12n, amended in
//! place; contract specification C04.19.3): the run's member facts, read by a
//! pre-pass before any unit is analysed, so a unit decides a member invocation
//! over the run's closed set instead of its own.
//!
//! USER DECISION 2026-10-14 ("Build the agent's recommended set"): **R1**, a
//! facts pre-pass so a unit decides over the run's set, the fold staying
//! demote-only; **F1**, member facts read from every Fluent Bit production
//! unit; **E1**, a run-closed empty set decides "invokes nothing"; **Q2**,
//! a declared setter's registration
//! (`resource_callback_member_registered(conf, TAG.FIELD, cb)`) is a store of
//! its actual at every call the run makes; **D1**, a constructor's stated
//! default (`quant live #result: TAG.FIELD |-> f;`) is a store of `f`.
//!
//! The pre-pass itself is `qcore_audit::member_prepass`; this module holds
//! what it read ([`RunMemberFacts`]) and installs it on the analysing thread
//! ([`scoped`]) for [`crate::legacy_c`]'s callback route to read
//! ([`installed`]). Card MEMBER-PREPASS-OTHER-ROUTES: the pinned, current
//! and no-build routes all install it when a declaration invokes a member,
//! and a checkpoint carries the run's closures for its composer. With
//! nothing installed (an analysis outside those routes) a unit decides over
//! its own facts as before and an empty set is refused.
//!
//! Card **CALLBACK-MEMBER-NON-C-UNITS** (rule 12n, amended in place): an
//! unread C++ unit whose preprocessed text is the whole unit is scoped
//! ([`RunMemberFacts::scoped`]): it opens only a member whose closure-graph
//! tokens it names, the reading by which the pre-pass skips a C unit naming
//! no token, applied to each member's own graph
//! (`QCore.MemberNonCUnits.a_scoped_unit_naming_no_graph_token_keeps_the_run_set`).
//! Every other unread unit still opens every member.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};

use crate::callback_member_closure::{Closure, Flow, MemberFacts, Prepared, closure_prepared};

mod units_serde {
    use std::fmt;

    use serde::de::{Error as DeError, SeqAccess, Visitor};
    use serde::ser::Error as SerError;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::callback_member_closure::MemberFacts;

    pub fn serialize<S: Serializer>(
        units: &[MemberFacts],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            units.serialize(serializer)
        } else {
            // `MemberFacts` uses `skip_serializing_if` and internally-tagged
            // enums (`Flow`, `OpaqueTarget`) that non-self-describing binary
            // formats such as `postcard` cannot deserialize directly; encode
            // the unit vector as canonical JSON bytes inside binary frames.
            let json = serde_json::to_vec(units).map_err(S::Error::custom)?;
            serializer.serialize_bytes(&json)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Vec<MemberFacts>, D::Error> {
        if deserializer.is_human_readable() {
            Vec::<MemberFacts>::deserialize(deserializer)
        } else {
            struct BytesVisitor;
            impl<'de> Visitor<'de> for BytesVisitor {
                type Value = Vec<MemberFacts>;

                fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str("JSON-encoded MemberFacts byte buffer")
                }

                fn visit_borrowed_bytes<E: DeError>(self, v: &'de [u8]) -> Result<Self::Value, E> {
                    serde_json::from_slice(v).map_err(E::custom)
                }

                fn visit_bytes<E: DeError>(self, v: &[u8]) -> Result<Self::Value, E> {
                    serde_json::from_slice(v).map_err(E::custom)
                }

                fn visit_byte_buf<E: DeError>(self, v: Vec<u8>) -> Result<Self::Value, E> {
                    serde_json::from_slice(&v).map_err(E::custom)
                }

                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                    let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0));
                    while let Some(byte) = seq.next_element::<u8>()? {
                        out.push(byte);
                    }
                    serde_json::from_slice(&out).map_err(DeError::custom)
                }
            }

            deserializer.deserialize_bytes(BytesVisitor)
        }
    }
}

/// What the pre-pass read: every read unit's facts, the declared
/// registrations and stated defaults as one more unit, and the units it could
/// not read although they may name a token of a member's closure.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RunMemberFacts {
    /// Every unit read for its facts, then the declarations' unit.
    #[serde(with = "units_serde")]
    pub units: Vec<MemberFacts>,
    /// A unit that may name a token of a member's closure but whose facts
    /// were not read (a C++ or assembly unit, a failed preprocessing or
    /// Clang run), with why. Such a unit opens every member, except a unit
    /// of [`Self::scoped`].
    pub unread: BTreeMap<String, String>,
    /// Card CALLBACK-MEMBER-NON-C-UNITS: the unread C++ units whose
    /// preprocessed text is the whole unit, each with the tokens of
    /// [`Self::checked`] it names. Such a unit opens only a member whose
    /// closure-graph tokens it names (or a member with a graph token outside
    /// `checked`, which was never looked for).
    pub scoped: BTreeMap<String, BTreeSet<String>>,
    /// The tokens every unit of `scoped` was checked against: the pre-pass's
    /// final tokens.
    pub checked: BTreeSet<String>,
    /// The units' stores by normal key, built once.
    #[serde(skip)]
    prepared: OnceLock<Prepared>,
    /// Every function the facts name as a value, built once.
    #[serde(skip)]
    named_functions: OnceLock<BTreeSet<String>>,
    /// Card ADMIN-UNIT-SLOWDOWN: every member's closure already computed
    /// ([`Self::closure`]). Like `prepared`, it rests on the facts above not
    /// changing once one was asked for.
    #[serde(skip)]
    closures: Mutex<BTreeMap<String, Closure>>,
}

impl RunMemberFacts {
    /// The facts the pre-pass read.
    #[must_use]
    pub fn new(units: Vec<MemberFacts>, unread: BTreeMap<String, String>) -> Self {
        Self {
            units,
            unread,
            scoped: BTreeMap::new(),
            checked: BTreeSet::new(),
            prepared: OnceLock::new(),
            named_functions: OnceLock::new(),
            closures: Mutex::default(),
        }
    }

    /// Clone these facts with every unit's `lifetime_source` stripped.
    ///
    /// Isolated Stage 1 workers receive precomputed
    /// [`crate::loop_lifetime_summary::RunEvidence`] from the coordinator and
    /// never read per-unit `lifetime_source` (which accounts for >95% of
    /// serialized `RunMemberFacts` size on large corpora).
    #[must_use]
    pub fn without_lifetime_source(&self) -> Self {
        let units = self
            .units
            .iter()
            .map(|unit| {
                let mut stripped = unit.clone();
                stripped.lifetime_source = None;
                stripped
            })
            .collect();
        Self {
            units,
            unread: self.unread.clone(),
            scoped: self.scoped.clone(),
            checked: self.checked.clone(),
            prepared: OnceLock::new(),
            named_functions: OnceLock::new(),
            closures: Mutex::default(),
        }
    }

    /// Card **LINKER-RUN-MEMBER-FACTS** (FFL1): monotonically combine `other`
    /// into `self`, uniting unit facts and unread sets while preserving
    /// fail-closed scoping and opening invariants:
    ///
    /// * every unit in `other.units` is appended to `self.units`, so all
    ///   stores, calls, address-taken flags, opaque writes and open flows
    ///   from both sides are retained;
    /// * `unread` is the union of both sides' unread units;
    /// * an unread unit remains in `scoped` only if every side that marks it
    ///   unread also scopes it, with the union of its named tokens (if any
    ///   side leaves it unscoped, it stays unscoped and opens every member);
    /// * `checked` is intersected across sides that contribute a surviving
    ///   scoped unit, so a token never checked against a scoped unit still
    ///   opens that member;
    /// * all derived caches (`prepared`, `named_functions`, `closures`) are
    ///   invalidated.
    pub fn merge(&mut self, other: Self) {
        self.units.extend(other.units);

        let self_unread = std::mem::take(&mut self.unread);
        let self_scoped = std::mem::take(&mut self.scoped);
        let self_checked = std::mem::take(&mut self.checked);

        let mut merged_unread = self_unread.clone();
        for (unit, why) in &other.unread {
            merged_unread
                .entry(unit.clone())
                .and_modify(|existing| {
                    if why < existing {
                        existing.clone_from(why);
                    }
                })
                .or_insert_with(|| why.clone());
        }

        let mut merged_scoped = BTreeMap::new();
        let mut self_contributed_scoped = false;
        let mut other_contributed_scoped = false;

        for unit in merged_unread.keys() {
            let in_self = self_unread.contains_key(unit);
            let in_other = other.unread.contains_key(unit);
            let self_tokens = in_self.then(|| self_scoped.get(unit)).flatten();
            let other_tokens = in_other.then(|| other.scoped.get(unit)).flatten();

            // Fail-closed: if a side lists `unit` as unread without scoping
            // it, `unit` opens every member and must stay unscoped.
            if (in_self && self_tokens.is_none()) || (in_other && other_tokens.is_none()) {
                continue;
            }

            let mut combined = BTreeSet::new();
            if let Some(tokens) = self_tokens {
                self_contributed_scoped = true;
                combined.extend(tokens.iter().cloned());
            }
            if let Some(tokens) = other_tokens {
                other_contributed_scoped = true;
                combined.extend(tokens.iter().cloned());
            }
            merged_scoped.insert(unit.clone(), combined);
        }

        let merged_checked = match (self_contributed_scoped, other_contributed_scoped) {
            (true, true) => self_checked.intersection(&other.checked).cloned().collect(),
            (true, false) => self_checked,
            (false, true) => other.checked,
            (false, false) => BTreeSet::new(),
        };

        self.unread = merged_unread;
        self.scoped = merged_scoped;
        self.checked = merged_checked;
        self.prepared = OnceLock::new();
        self.named_functions = OnceLock::new();
        self.closures = Mutex::default();
    }

    /// Card **LINKER-RUN-MEMBER-FACTS** (FFL1): monotonically merge a sequence
    /// of per-unit [`RunMemberFacts`] into one run-wide value.
    #[must_use]
    pub fn merge_all(iter: impl IntoIterator<Item = Self>) -> Self {
        let mut merged = Self::default();
        for facts in iter {
            merged.merge(facts);
        }
        merged
    }

    /// Card **CURRENT-RUN-WORKER-SPIN** (rule 4c, amended): every function
    /// any member's run closure can deliver. A closure reads a member's
    /// stores (every unit's, the declarations' stated defaults included) and,
    /// for a stored formal of a setter, that setter's actuals at the same
    /// position at every call, transitively through further formals
    /// ([`crate::callback_member_closure::closure`]'s `Member` and `Formal`
    /// nodes). This set is the union of every such reading over every member
    /// and every unit, ignoring the closure's scope and opening conditions,
    /// so it holds every candidate of every closure: a function outside it
    /// and unspelled in a unit is never a candidate of that unit's member
    /// invocations.
    #[must_use]
    pub fn named_functions(&self) -> &BTreeSet<String> {
        self.named_functions.get_or_init(|| {
            let mut names = BTreeSet::new();
            let mut formals = Vec::new();
            let mut seen = BTreeSet::new();
            let mut read = |flow: &Flow, formals: &mut Vec<(String, usize)>| match flow {
                Flow::Function { name } => {
                    names.insert(name.clone());
                }
                Flow::Formal { function, index } | Flow::ErasedFormal { function, index } => {
                    formals.push((function.clone(), *index));
                }
                Flow::Null | Flow::Member { .. } | Flow::Open { .. } => {}
            };
            for unit in &self.units {
                for flow in unit.stores.values().flatten() {
                    read(flow, &mut formals);
                }
            }
            while let Some(formal) = formals.pop() {
                if !seen.insert(formal.clone()) {
                    continue;
                }
                let (function, index) = formal;
                for unit in &self.units {
                    for calls in [&unit.calls, &unit.erased_calls] {
                        if let Some(flows) = calls.get(&function).and_then(|at| at.get(&index)) {
                            for flow in flows {
                                read(flow, &mut formals);
                            }
                        }
                    }
                }
            }
            names
        })
    }

    /// Card **LINK-STANDING-MEMBER-CALL-TYPE** (rule 40): every member key
    /// (`TAG.FIELD`) whose run-wide flows can deliver `function` as a callback
    /// candidate — directly stored into the member, forwarded through another
    /// member (`Flow::Member`), or passed as an actual to a setter formal
    /// (`Flow::Formal` / `Flow::ErasedFormal`), transitively.
    #[must_use]
    pub fn members_delivering(&self, function: &str) -> BTreeSet<String> {
        let mut all_members = BTreeSet::new();
        for unit in &self.units {
            all_members.extend(unit.stores.keys().cloned());
        }
        let mut delivering = BTreeSet::new();
        for root in all_members {
            let mut seen_members = BTreeSet::from([root.clone()]);
            let mut member_queue = vec![root.clone()];
            let mut seen_formals = BTreeSet::new();
            let mut formal_queue = Vec::new();
            let mut found = false;

            while !found && (!member_queue.is_empty() || !formal_queue.is_empty()) {
                while let Some(member) = member_queue.pop() {
                    for unit in &self.units {
                        if let Some(flows) = unit.stores.get(&member) {
                            for flow in flows {
                                match flow {
                                    Flow::Function { name } if name == function => {
                                        found = true;
                                        break;
                                    }
                                    Flow::Member { member: next } => {
                                        if seen_members.insert(next.clone()) {
                                            member_queue.push(next.clone());
                                        }
                                    }
                                    Flow::Formal {
                                        function: callee,
                                        index,
                                    }
                                    | Flow::ErasedFormal {
                                        function: callee,
                                        index,
                                    } => {
                                        let key = (callee.clone(), *index);
                                        if seen_formals.insert(key.clone()) {
                                            formal_queue.push(key);
                                        }
                                    }
                                    Flow::Function { .. } | Flow::Null | Flow::Open { .. } => {}
                                }
                            }
                        }
                        if found {
                            break;
                        }
                    }
                    if found {
                        break;
                    }
                }
                if found {
                    break;
                }
                while let Some((callee, index)) = formal_queue.pop() {
                    for unit in &self.units {
                        for calls in [&unit.calls, &unit.erased_calls] {
                            if let Some(flows) = calls.get(&callee).and_then(|at| at.get(&index)) {
                                for flow in flows {
                                    match flow {
                                        Flow::Function { name } if name == function => {
                                            found = true;
                                            break;
                                        }
                                        Flow::Member { member: next } => {
                                            if seen_members.insert(next.clone()) {
                                                member_queue.push(next.clone());
                                            }
                                        }
                                        Flow::Formal {
                                            function: next_callee,
                                            index: next_index,
                                        }
                                        | Flow::ErasedFormal {
                                            function: next_callee,
                                            index: next_index,
                                        } => {
                                            let key = (next_callee.clone(), *next_index);
                                            if seen_formals.insert(key.clone()) {
                                                formal_queue.push(key);
                                            }
                                        }
                                        Flow::Function { .. } | Flow::Null | Flow::Open { .. } => {}
                                    }
                                }
                            }
                            if found {
                                break;
                            }
                        }
                        if found {
                            break;
                        }
                    }
                    if found {
                        break;
                    }
                }
            }

            if found {
                delivering.insert(root);
            }
        }
        delivering
    }

    /// Card CALLBACK-MEMBER-NON-C-UNITS: the same facts, with the unread
    /// units whose reading is scoped to the members they name. A unit of
    /// `scoped` that is not in `unread` is ignored (it opens nothing it
    /// would not open unread).
    #[must_use]
    pub fn with_scoped(
        mut self,
        checked: BTreeSet<String>,
        scoped: BTreeMap<String, BTreeSet<String>>,
    ) -> Self {
        self.checked = checked;
        self.scoped = scoped
            .into_iter()
            .filter(|(unit, _)| self.unread.contains_key(unit))
            .collect();
        // A scoped unit opens fewer members than an unread one.
        self.closures = Mutex::default();
        self
    }

    /// Why the unread `unit` opens a member whose closure graph names
    /// `tokens`, or `None` when its reading keeps the member's set (rule 12n,
    /// card CALLBACK-MEMBER-NON-C-UNITS): a unit outside [`Self::scoped`]
    /// opens every member; a scoped unit opens it when it names one of the
    /// tokens, or when a token was never checked against it.
    #[must_use]
    pub fn opens(&self, unit: &str, tokens: &BTreeSet<String>) -> Option<String> {
        let why = self.unread.get(unit)?;
        let Some(named) = self.scoped.get(unit) else {
            return Some(why.clone());
        };
        let unchecked = tokens.difference(&self.checked).next();
        if let Some(token) = unchecked {
            return Some(format!(
                "{why}, not checked for the member's token `{token}`"
            ));
        }
        let hits = named.intersection(tokens).take(3).collect::<Vec<_>>();
        if hits.is_empty() {
            return None;
        }
        Some(format!(
            "{why}, naming {}",
            hits.iter()
                .map(|token| format!("`{token}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ))
    }

    /// The unread units that open `member`, with why (card
    /// CALLBACK-MEMBER-NON-C-UNITS: evidence for the pre-pass section).
    #[must_use]
    pub fn opening(&self, member: &str) -> BTreeMap<String, String> {
        let views = self.units.iter().collect::<Vec<_>>();
        let tokens = closure_prepared(&views, self.prepared(), member).1;
        self.opening_over(&tokens)
    }

    fn opening_over(&self, tokens: &BTreeSet<String>) -> BTreeMap<String, String> {
        self.unread
            .keys()
            .filter_map(|unit| Some((unit.clone(), self.opens(unit, tokens)?)))
            .collect()
    }

    fn prepared(&self) -> &Prepared {
        self.prepared.get_or_init(|| {
            let views = self.units.iter().collect::<Vec<_>>();
            Prepared::of(&views)
        })
    }

    /// The normal forms of a declared member over the run's records (rule
    /// 12n, Q3). `Err` when it is not a function-pointer member of a record
    /// the run defines: such a member is never decided over the run's set,
    /// so a misspelled member can never read as "invokes nothing".
    ///
    /// # Errors
    /// Why the member is not read.
    pub fn normalise(&self, member: &str) -> Result<BTreeSet<String>, String> {
        self.prepared().tables.normalise(member)
    }

    /// Whether a declared member key is decided over the run's set (rule
    /// 12n); `Err` with why it is not.
    ///
    /// A member (`slot` false) is decided only when it is a function-pointer
    /// member of a record the run defines ([`Self::normalise`]). Card
    /// **OPENSSL-SSL-CTX-CALLBACK-SLOTS** (rule 12n, amended in place;
    /// C04.19.3): a slot of a record the library keeps opaque (`slot` true,
    /// `resource_callback_slot_invoked`) is decided only while no unit of the
    /// run defines `struct TAG` (no unit can then store into it: C admits no
    /// member access through an incomplete type, so its only writers are the
    /// declarations) and only when a declaration registers it (some unit,
    /// the declarations' own, stores a setter's formal under exactly that
    /// key). A slot whose record a unit defines, or that nothing registers,
    /// is never decided: its writers are not the declarations alone.
    ///
    /// # Errors
    /// Why the key is not decided.
    pub fn decides(&self, member: &str, slot: bool) -> Result<(), String> {
        if !slot {
            return self.normalise(member).map(|_| ()).map_err(|why| {
                format!("`{member}` is not a member the run's records define ({why})")
            });
        }
        let Some((tag, field)) = member.split_once('.') else {
            return Err(format!("`{member}` names no slot"));
        };
        if field.is_empty() || field.contains('.') {
            return Err(format!("`{member}` is not one field below a record's tag"));
        }
        if self.prepared().tables.defines(tag) {
            return Err(format!(
                "`{member}` is a slot of a record the library keeps opaque, but a unit of the run \
                 defines `struct {tag}`: its stores are not the declarations' alone"
            ));
        }
        let registered = self.units.iter().any(|unit| {
            unit.stores
                .get(member)
                .is_some_and(|flows| flows.iter().any(|flow| matches!(flow, Flow::Formal { .. })))
        });
        if !registered {
            return Err(format!(
                "no declaration registers the slot `{member}`: its writers are not declared"
            ));
        }
        Ok(())
    }

    /// The run's closure of `member`: open while any unread unit opens it
    /// ([`Self::opens`]).
    ///
    /// Card ADMIN-UNIT-SLOWDOWN: computed once per member. The answer reads
    /// only this value's facts and `member`, records nothing, and every CFG
    /// build of a body calling a member's invoker asks for it again.
    pub fn closure(&self, member: &str) -> Closure {
        let kept = |closures: &Mutex<BTreeMap<String, Closure>>| {
            closures
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get(member)
                .cloned()
        };
        if let Some(closure) = kept(&self.closures) {
            return closure;
        }
        // Computed outside the lock: two threads may both compute it, equally.
        let closure = self.compute_closure(member);
        self.closures
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(member.to_owned(), closure.clone());
        closure
    }

    fn compute_closure(&self, member: &str) -> Closure {
        let views = self.units.iter().collect::<Vec<_>>();
        let (result, tokens) = closure_prepared(&views, self.prepared(), member);
        let opening = self.opening_over(&tokens);
        if opening.is_empty() {
            return result;
        }
        let reason = format!(
            "{} unit(s) of the run may name it but were not read (first: {})",
            opening.len(),
            opening
                .iter()
                .next()
                .map(|(unit, why)| format!("{unit}: {why}"))
                .unwrap_or_default()
        );
        Err(match result {
            Ok(_) => BTreeSet::from([reason]),
            Err(mut open) => {
                open.insert(reason);
                open
            }
        })
    }
}

/// A declared registration: `function`'s parameter `index` is stored into
/// `member` at every call (`resource_callback_member_registered(P, TAG.FIELD,
/// F)` with `P` a parameter), or `function`'s result holds `value` in
/// `member` (a stated default, `quant live #result: TAG.FIELD |-> f;`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum DeclaredStore {
    /// A setter's parameter.
    Parameter {
        member: String,
        function: String,
        index: usize,
    },
    /// A constructor's stated function default.
    Default { member: String, function: String },
}

/// The declarations' unit: each registration a store of the setter's formal
/// (so the closure reads the setter's actuals at every call the run makes,
/// opening on an address-taken setter), each stated default a store of the
/// named function.
#[must_use]
pub fn declarations_unit(stores: &[DeclaredStore]) -> MemberFacts {
    let mut facts = MemberFacts::default();
    for store in stores {
        let (member, flow) = match store {
            DeclaredStore::Parameter {
                member,
                function,
                index,
            } => (
                member,
                Flow::Formal {
                    function: function.clone(),
                    index: *index,
                },
            ),
            DeclaredStore::Default { member, function } => (
                member,
                Flow::Function {
                    name: function.clone(),
                },
            ),
        };
        facts.stores.entry(member.clone()).or_default().insert(flow);
    }
    facts
}

thread_local! {
    static INSTALLED: RefCell<Option<Arc<RunMemberFacts>>> = const { RefCell::new(None) };
}

/// Run `f` with `facts` installed on this thread (the pinned route wraps each
/// unit's analysis), restoring what was installed before.
pub fn scoped<T>(facts: Option<Arc<RunMemberFacts>>, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Arc<RunMemberFacts>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            let previous = self.0.take();
            INSTALLED.with(|cell| *cell.borrow_mut() = previous);
        }
    }
    let previous = INSTALLED.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), facts));
    let _restore = Restore(previous);
    f()
}

/// The run's facts installed on this thread, if any.
#[must_use]
pub fn installed() -> Option<Arc<RunMemberFacts>> {
    INSTALLED.with(|cell| cell.borrow().clone())
}

/// `RUN_DECISION_VECTORS` (`QCore.AppRkCallbacks.runDecisionVectors`): a run
/// closure (`None` open) and whether a member invocation over identity
/// candidates is decided (E1: a closed empty set invokes nothing).
#[cfg(test)]
pub(crate) const RUN_DECISION_VECTORS: &[(Option<&[&str]>, bool)] = &[
    (None, false),
    (Some(&[]), true),
    (Some(&["a"]), true),
    (Some(&["a", "b"]), true),
];

/// `SCOPED_VECTORS` (`QCore.MemberNonCUnits.scopedVectors`): an unread unit
/// (`None`: not scoped, so its tokens are unknown; `Some(named)`: a scoped
/// C++ unit naming `named`), the checked tokens, a member's graph tokens, and
/// whether the unit opens the member.
#[cfg(test)]
#[allow(clippy::type_complexity)]
pub(crate) const SCOPED_VECTORS: &[(Option<&[&str]>, &[&str], &[&str], bool)] = &[
    (None, &["cmt"], &["cmt"], true),
    (None, &[], &[], true),
    (Some(&[]), &["cmt"], &["cmt"], false),
    (Some(&["event"]), &["cmt", "event"], &["cmt"], false),
    (Some(&["cmt", "event"]), &["cmt", "event"], &["cmt"], true),
    (Some(&[]), &["cmt"], &["cmt", "cio_options"], true),
    (
        Some(&["event"]),
        &["event", "rd_kafka_s"],
        &["rd_kafka_s", "rd_kafka_conf_s"],
        true,
    ),
    (
        Some(&["event"]),
        &["event", "rd_kafka_s", "rd_kafka_conf_s"],
        &["rd_kafka_s", "rd_kafka_conf_s"],
        false,
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::callback_member_closure::closure_tokens;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn scoped_vectors_hold() {
        for (named, checked, graph, opens) in SCOPED_VECTORS {
            let mut run = RunMemberFacts::new(
                Vec::new(),
                BTreeMap::from([(
                    "u.cpp".to_owned(),
                    "a unit that is not C (`cpp`)".to_owned(),
                )]),
            );
            if let Some(named) = named {
                run = run.with_scoped(
                    set(checked),
                    BTreeMap::from([("u.cpp".to_owned(), set(named))]),
                );
            }
            assert_eq!(
                run.opens("u.cpp", &set(graph)).is_some(),
                *opens,
                "{named:?} {checked:?} {graph:?}"
            );
        }
        assert_eq!(SCOPED_VECTORS.len(), 8);
    }

    #[test]
    fn a_scoped_unit_opens_only_the_members_it_names() {
        // Unit 0 stores `h` into `T.f` and `g` into `U.g`; the unread C++
        // unit names `U` only.
        let mut unit = MemberFacts::default();
        unit.stores
            .entry("T.f".into())
            .or_default()
            .insert(Flow::Function { name: "h".into() });
        unit.stores
            .entry("U.g".into())
            .or_default()
            .insert(Flow::Function { name: "g".into() });
        let unread = BTreeMap::from([(
            "x.cpp".to_owned(),
            "a unit that is not C (`cpp`)".to_owned(),
        )]);
        let tokens = closure_tokens(&[&unit], "T.f")
            .union(&closure_tokens(&[&unit], "U.g"))
            .cloned()
            .collect::<BTreeSet<_>>();
        assert!(tokens.contains("T") && tokens.contains("U"), "{tokens:?}");
        let scoped = RunMemberFacts::new(vec![unit.clone()], unread.clone()).with_scoped(
            tokens.clone(),
            BTreeMap::from([("x.cpp".to_owned(), set(&["U"]))]),
        );
        assert_eq!(scoped.closure("T.f"), Ok(set(&["h"])));
        let open = scoped.closure("U.g").unwrap_err();
        assert!(
            open.iter()
                .any(|why| why.contains("x.cpp") && why.contains("naming `U`")),
            "{open:?}"
        );
        assert_eq!(scoped.opening("T.f"), BTreeMap::new());
        // Unscoped, the same unit opens both members, as before.
        let unscoped = RunMemberFacts::new(vec![unit.clone()], unread.clone());
        assert!(unscoped.closure("T.f").is_err());
        assert!(unscoped.closure("U.g").is_err());
        // A token never checked against the unit opens the member.
        let unchecked = RunMemberFacts::new(vec![unit.clone()], unread.clone()).with_scoped(
            set(&["U"]),
            BTreeMap::from([("x.cpp".to_owned(), set(&[]))]),
        );
        let open = unchecked.closure("T.f").unwrap_err();
        assert!(
            open.iter()
                .any(|why| why.contains("not checked for the member's token `T`")),
            "{open:?}"
        );
        // A scoped entry for a unit that is not unread is ignored.
        let stray = RunMemberFacts::new(vec![unit], BTreeMap::new())
            .with_scoped(tokens, BTreeMap::from([("y.cpp".to_owned(), set(&["T"]))]));
        assert!(stray.scoped.is_empty());
        assert_eq!(stray.closure("T.f"), Ok(set(&["h"])));
    }

    /// Card ADMIN-UNIT-SLOWDOWN: a kept answer is the computed one, open or
    /// closed, per member; scoping an unread unit drops the kept answers.
    #[test]
    fn a_kept_closure_is_the_computed_one_and_scoping_drops_it() {
        let mut unit = MemberFacts::default();
        for (member, name) in [("T.f", "h"), ("U.g", "g")] {
            unit.stores.insert(
                member.to_owned(),
                BTreeSet::from([Flow::Function { name: name.into() }]),
            );
        }
        let unread = BTreeMap::from([("x.cpp".to_owned(), "not C".to_owned())]);
        let run = RunMemberFacts::new(vec![unit.clone()], unread);
        for member in ["T.f", "U.g", "T.f", "V.none", "V.none"] {
            assert_eq!(run.closure(member), run.compute_closure(member), "{member}");
        }
        assert!(run.closure("T.f").is_err());
        let mut tokens = closure_tokens(&[&unit], "T.f");
        tokens.extend(closure_tokens(&[&unit], "U.g"));
        let scoped = run.with_scoped(tokens, BTreeMap::from([("x.cpp".to_owned(), set(&["U"]))]));
        assert_eq!(scoped.closure("T.f"), Ok(set(&["h"])));
        assert!(scoped.closure("U.g").is_err());
    }

    #[test]
    fn a_registration_reads_the_setters_actuals_at_every_call() {
        // Unit 0 calls the setter with `h`; the declarations' unit stores the
        // setter's formal 1 into `T.f`.
        let mut caller = MemberFacts::default();
        caller
            .calls
            .entry("set_f".into())
            .or_default()
            .insert(1, BTreeSet::from([Flow::Function { name: "h".into() }]));
        let declared = declarations_unit(&[DeclaredStore::Parameter {
            member: "T.f".into(),
            function: "set_f".into(),
            index: 1,
        }]);
        let run = RunMemberFacts::new(vec![caller.clone(), declared.clone()], BTreeMap::new());
        assert_eq!(run.closure("T.f"), Ok(BTreeSet::from(["h".to_owned()])));
        // A stated default joins the set.
        let with_default = RunMemberFacts::new(
            vec![
                caller.clone(),
                declared.clone(),
                declarations_unit(&[DeclaredStore::Default {
                    member: "T.f".into(),
                    function: "d".into(),
                }]),
            ],
            BTreeMap::new(),
        );
        assert_eq!(
            with_default.closure("T.f"),
            Ok(BTreeSet::from(["d".to_owned(), "h".to_owned()]))
        );
        // An address-taken setter opens it.
        let mut taken = caller.clone();
        taken.address_taken.insert("set_f".into());
        let taken = RunMemberFacts::new(vec![taken, declared.clone()], BTreeMap::new());
        assert!(taken.closure("T.f").is_err());
        // An unread unit opens it.
        let unread = RunMemberFacts::new(
            vec![caller, declared],
            BTreeMap::from([("x.cpp".to_owned(), "a C++ unit".to_owned())]),
        );
        assert!(unread.closure("T.f").is_err());
    }

    #[test]
    fn a_scoped_installation_is_restored() {
        assert!(installed().is_none());
        let facts = Arc::new(RunMemberFacts::default());
        scoped(Some(facts.clone()), || {
            assert!(installed().is_some());
            scoped(None, || assert!(installed().is_none()));
            assert!(installed().is_some());
        });
        assert!(installed().is_none());
    }

    #[test]
    fn run_decision_vectors_hold() {
        use crate::callback_contracts::{Decision, decide_run};
        for (closure, admitted) in RUN_DECISION_VECTORS {
            let classes = closure.map(|names| {
                names
                    .iter()
                    .map(|name| {
                        (
                            (*name).to_owned(),
                            crate::callback_contracts::CandidateClass::Identity,
                        )
                    })
                    .collect::<Vec<_>>()
            });
            let decision = decide_run(classes.as_deref().ok_or(()));
            assert_eq!(decision == Decision::Identity, *admitted, "{closure:?}");
        }
        assert_eq!(RUN_DECISION_VECTORS.len(), 4);
    }

    #[test]
    fn serde_json_and_postcard_round_trip() {
        use crate::callback_member_closure::OpaqueTarget;

        let mut unit_a = MemberFacts::default();
        unit_a
            .stores
            .entry("T.f".into())
            .or_default()
            .insert(Flow::Function {
                name: "cb_a".into(),
            });
        unit_a
            .stores
            .entry("U.g".into())
            .or_default()
            .insert(Flow::Open {
                why: "computed pointer".into(),
            });
        unit_a.calls.entry("set_h".into()).or_default().insert(
            1,
            BTreeSet::from([Flow::Function {
                name: "cb_h".into(),
            }]),
        );
        unit_a.opened.insert("W".into(), "memcpy into W".into());
        unit_a
            .opened_targets
            .entry("W".into())
            .or_default()
            .insert(OpaqueTarget::Untargeted);

        let declared = declarations_unit(&[
            DeclaredStore::Parameter {
                member: "V.h".into(),
                function: "set_h".into(),
                index: 1,
            },
            DeclaredStore::Default {
                member: "V.h".into(),
                function: "cb_default".into(),
            },
        ]);

        let unread = BTreeMap::from([(
            "x.cpp".to_owned(),
            "a unit that is not C (`cpp`)".to_owned(),
        )]);
        let mut checked = closure_tokens(&[&unit_a, &declared], "T.f");
        checked.extend(closure_tokens(&[&unit_a, &declared], "V.h"));
        checked.extend(closure_tokens(&[&unit_a, &declared], "U.g"));

        let original = RunMemberFacts::new(vec![unit_a, declared], unread)
            .with_scoped(checked, BTreeMap::from([("x.cpp".to_owned(), set(&["U"]))]));
        // Warm every derived cache before serializing to prove caches are
        // skipped and cleanly rebuilt on deserialize.
        assert_eq!(original.closure("T.f"), Ok(set(&["cb_a"])));
        assert_eq!(original.closure("V.h"), Ok(set(&["cb_default", "cb_h"])));
        assert!(original.closure("U.g").is_err());
        let expected_named = original.named_functions().clone();

        let json = serde_json::to_string(&original).expect("serde_json encode");
        let from_json: RunMemberFacts = serde_json::from_str(&json).expect("serde_json decode");

        let bin = postcard::to_stdvec(&original).expect("postcard encode");
        let from_postcard: RunMemberFacts = postcard::from_bytes(&bin).expect("postcard decode");

        for (label, decoded) in [("serde_json", from_json), ("postcard", from_postcard)] {
            assert_eq!(decoded.units, original.units, "{label} units");
            assert_eq!(decoded.unread, original.unread, "{label} unread");
            assert_eq!(decoded.scoped, original.scoped, "{label} scoped");
            assert_eq!(decoded.checked, original.checked, "{label} checked");
            assert_eq!(decoded.closure("T.f"), Ok(set(&["cb_a"])), "{label} T.f");
            assert_eq!(
                decoded.closure("V.h"),
                Ok(set(&["cb_default", "cb_h"])),
                "{label} V.h"
            );
            assert!(decoded.closure("U.g").is_err(), "{label} U.g");
            assert_eq!(decoded.named_functions(), &expected_named, "{label} named");
        }

        // DeclaredStore round-trips in both formats.
        let stores = vec![
            DeclaredStore::Parameter {
                member: "T.f".into(),
                function: "set_f".into(),
                index: 2,
            },
            DeclaredStore::Default {
                member: "T.f".into(),
                function: "def_f".into(),
            },
        ];
        let ds_json = serde_json::to_string(&stores).expect("DeclaredStore json encode");
        assert_eq!(
            serde_json::from_str::<Vec<DeclaredStore>>(&ds_json)
                .expect("DeclaredStore json decode"),
            stores
        );
        let ds_bin = postcard::to_stdvec(&stores).expect("DeclaredStore postcard encode");
        assert_eq!(
            postcard::from_bytes::<Vec<DeclaredStore>>(&ds_bin)
                .expect("DeclaredStore postcard decode"),
            stores
        );
    }

    #[test]
    fn merge_is_commutative_and_associative_on_member_stores() {
        let make_a = || {
            let mut u = MemberFacts::default();
            u.stores
                .entry("T.f".into())
                .or_default()
                .insert(Flow::Function { name: "fa".into() });
            RunMemberFacts::new(vec![u], BTreeMap::new())
        };
        let make_b = || {
            let mut u = MemberFacts::default();
            u.stores
                .entry("T.f".into())
                .or_default()
                .insert(Flow::Function { name: "fb".into() });
            u.stores
                .entry("U.g".into())
                .or_default()
                .insert(Flow::Function { name: "gb".into() });
            RunMemberFacts::new(vec![u], BTreeMap::new())
        };
        let make_c = || {
            let mut u = MemberFacts::default();
            u.stores
                .entry("T.f".into())
                .or_default()
                .insert(Flow::Function { name: "fc".into() });
            u.stores
                .entry("U.g".into())
                .or_default()
                .insert(Flow::Function { name: "gc".into() });
            RunMemberFacts::new(vec![u], BTreeMap::new())
        };

        // Commutativity: A ⊔ B == B ⊔ A
        let mut ab = make_a();
        ab.merge(make_b());
        let mut ba = make_b();
        ba.merge(make_a());
        assert_eq!(ab.closure("T.f"), Ok(set(&["fa", "fb"])));
        assert_eq!(ab.closure("T.f"), ba.closure("T.f"));
        assert_eq!(ab.closure("U.g"), ba.closure("U.g"));
        assert_eq!(ab.named_functions(), ba.named_functions());

        // Associativity: (A ⊔ B) ⊔ C == A ⊔ (B ⊔ C) == merge_all([A, B, C])
        let mut left = make_a();
        left.merge(make_b());
        left.merge(make_c());

        let mut bc = make_b();
        bc.merge(make_c());
        let mut right = make_a();
        right.merge(bc);

        let all = RunMemberFacts::merge_all([make_a(), make_b(), make_c()]);
        for member in ["T.f", "U.g", "V.empty"] {
            assert_eq!(left.closure(member), right.closure(member), "{member}");
            assert_eq!(left.closure(member), all.closure(member), "{member}");
        }
        assert_eq!(left.closure("T.f"), Ok(set(&["fa", "fb", "fc"])));
        assert_eq!(left.closure("U.g"), Ok(set(&["gb", "gc"])));
        assert_eq!(left.closure("V.empty"), Ok(set(&[])));
        assert_eq!(left.named_functions(), right.named_functions());
        assert_eq!(left.named_functions(), all.named_functions());

        // Empty merge_all is the identity element.
        let empty = RunMemberFacts::merge_all(std::iter::empty());
        assert!(empty.units.is_empty());
        assert!(empty.unread.is_empty());
        assert!(empty.scoped.is_empty());
        assert!(empty.checked.is_empty());
    }

    #[test]
    fn merge_preserves_fail_closed_open_and_unread_flags() {
        let make_closed = || {
            let mut u = MemberFacts::default();
            u.stores
                .entry("T.f".into())
                .or_default()
                .insert(Flow::Function { name: "h".into() });
            RunMemberFacts::new(vec![u], BTreeMap::new())
        };
        let make_open_store = || {
            let mut u = MemberFacts::default();
            u.stores
                .entry("T.f".into())
                .or_default()
                .insert(Flow::Open {
                    why: "unknown function pointer".into(),
                });
            RunMemberFacts::new(vec![u], BTreeMap::new())
        };

        // Closed + Open MUST remain Open in both orders, even when the closed
        // side already cached its pre-merge closure.
        let mut closed_then_open = make_closed();
        assert_eq!(closed_then_open.closure("T.f"), Ok(set(&["h"])));
        closed_then_open.merge(make_open_store());
        assert!(closed_then_open.closure("T.f").is_err());

        let mut open_then_closed = make_open_store();
        open_then_closed.merge(make_closed());
        assert!(open_then_closed.closure("T.f").is_err());

        // Opaque record write in unit B opens T.f even when unit A is closed.
        let make_opaque = || {
            let mut u = MemberFacts::default();
            u.opened.insert("T".into(), "memcpy into T".into());
            RunMemberFacts::new(vec![u], BTreeMap::new())
        };
        assert!(
            RunMemberFacts::merge_all([make_closed(), make_opaque()])
                .closure("T.f")
                .is_err()
        );
        assert!(
            RunMemberFacts::merge_all([make_opaque(), make_closed()])
                .closure("T.f")
                .is_err()
        );

        // Unscoped unread unit in A + scoped unread entry for the same unit in
        // B MUST remain unscoped (opens every member) in both orders.
        let make_unscoped_unread = || {
            RunMemberFacts::new(
                Vec::new(),
                BTreeMap::from([("x.cpp".to_owned(), "not C".to_owned())]),
            )
        };
        let make_scoped_unread = || {
            RunMemberFacts::new(
                Vec::new(),
                BTreeMap::from([("x.cpp".to_owned(), "not C".to_owned())]),
            )
            .with_scoped(
                set(&["T", "f"]),
                BTreeMap::from([("x.cpp".to_owned(), set(&[]))]),
            )
        };
        let m1 = RunMemberFacts::merge_all([
            make_closed(),
            make_unscoped_unread(),
            make_scoped_unread(),
        ]);
        let m2 = RunMemberFacts::merge_all([
            make_closed(),
            make_scoped_unread(),
            make_unscoped_unread(),
        ]);
        assert!(!m1.scoped.contains_key("x.cpp"));
        assert!(!m2.scoped.contains_key("x.cpp"));
        assert!(m1.closure("T.f").is_err());
        assert!(m2.closure("T.f").is_err());

        // Disjoint checked sets on two scoped unread units MUST intersect so
        // neither unit silently skips checking an unchecked token.
        let scoped_a = RunMemberFacts::new(
            Vec::new(),
            BTreeMap::from([("a.cpp".to_owned(), "not C".to_owned())]),
        )
        .with_scoped(
            set(&["T", "f"]),
            BTreeMap::from([("a.cpp".to_owned(), set(&[]))]),
        );
        let scoped_b = RunMemberFacts::new(
            Vec::new(),
            BTreeMap::from([("b.cpp".to_owned(), "not C".to_owned())]),
        )
        .with_scoped(
            set(&["U", "g"]),
            BTreeMap::from([("b.cpp".to_owned(), set(&[]))]),
        );
        let merged_scoped = RunMemberFacts::merge_all([make_closed(), scoped_a, scoped_b]);
        assert!(merged_scoped.checked.is_empty());
        assert!(merged_scoped.closure("T.f").is_err());
    }
}
