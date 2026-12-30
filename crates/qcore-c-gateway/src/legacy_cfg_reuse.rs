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

//! Card **UNIT-CFG-BUILD-REUSE** (`UNIT-DERIVATION-REPEATS-CFG-BUILDS`): one
//! CFG build answered for every later build of the same pass whose inputs are
//! equal.
//!
//! Every summary route of `derive_custody_summaries` builds the body it asks
//! about, and most ask under the environment the route before them asked
//! under. A build is a function of its inputs, so the second is the first
//! one's answer, provided the key holds **everything** a build reads and a hit
//! records everything the build records.
//!
//! # The key
//!
//! Compared by value, never by a digest: [`Inputs`]. Its parts are the
//! function, the token stream, the resource environment, the contract given
//! for the function's own body, the two return admissions, and the
//! [`Ambient`] state of the thread. Two things need no part, because they
//! cannot change while a [`Scope`] is open: the process's (the rule switch
//! list, the Clang resolution, the environment variables) and the pass's
//! unit-wide scan cache, whose slots are written once and which opens and
//! closes with the scope.
//!
//! # What is never kept
//!
//! * a build outside a [`Scope`], or while a census, parity or IR-capture sink
//!   is open: those streams write one row per build;
//! * a build inside another build: the outer one's recording holds it;
//! * a build entered while a statement of another lowering is being read
//!   ([`Ambient::read`] answers `None`);
//! * a build that read state the key does not hold. Each such reader calls
//!   [`unkeyed_read`], which marks the build being recorded, so its answer is
//!   used once and dropped. A new ambient reader that calls it is safe by
//!   default; one that does not must be a key part.
//! * a build that filled a slot of the scan cache, or asked the one-entry
//!   lifetime-source cache ([`crate::typed_access_path::current_lifetime_source`]):
//!   both record lookups when they read and none when they answer, so an equal
//!   later build records less. They call [`unkeyed_read`] too. The other memos
//!   (Clang launches, layouts, declared texts) look no contract up.
//!
//! # What a hit records
//!
//! A build writes only into thread-scoped sinks. While one is recorded, each
//! sink is replaced by an empty one ([`Layer`]); when it ends, on unwinding
//! too, the enclosing sinks are put back and what the build wrote is joined
//! into them. A hit joins the kept writes into the sinks open at the hit by
//! the same code, so the first build and every hit record alike.
//!
//! The lookup record of an environment (`qcore_schemas::contract_lookup_record`)
//! is a set that is never rolled back, and the key holds its identity, so the
//! first build's reads are already in the set a hit would write.
//!
//! # Checking
//!
//! In test builds, and in a build with the `cfg-reuse-check` feature, every
//! hit is built again and compared, result and writes alike
//! ([`check::hit`]); a difference panics. `tests/unit/legacy_cfg_reuse.rs`
//! holds the inventory of the crate's thread-scoped and process-wide state,
//! each with the class above that covers it, so a new one is refused until it
//! is classified.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use qcore_schemas::contract::RestrictedEnvironment;
use qcore_schemas::contract_lookup_record::{LookupLog, LookupRecorder};

use super::{
    LegacyCError, LegacyCfg, ResourceContracts, ResourceFunctionContract, Token, enum_projection,
    handoff_direct_route, keep_or_deliver, out_slot_rewrite, transparent_union,
    value_connective_route,
};
use crate::arm_obligations::{self, FrameCarriage};
use crate::contract_dependencies::{self, LayerRecord, RecordLayer, RecordingState, attribution};
use crate::member_run_facts::RunMemberFacts;
use crate::sync_run_facts::RunSyncFacts;
use crate::typed_access_path::{SourceIdentity, source_identity};

/// Builds kept per pass. Card UNIT-FINAL-ROWS-REBUILD-CFG: sized so a unit's
/// derivation builds remain available when the final-row pass analyses each
/// function under the evolved environment.
const BUILDS: usize = 512;
/// Distinct token streams, whole environments and source-assumption tables
/// kept per pass.
const VALUES: usize = 4;

/// Every variable that turns on a stream the parser or a build writes one row
/// to per build. All are named whatever features are compiled in.
pub(super) const SINK_VARIABLES: &[&str] = &[
    "QCORE_ACCESS_PATH_CENSUS",
    "QCORE_CALLEE_SCOPE_CENSUS",
    "QCORE_CALL_ARGUMENT_CENSUS",
    "QCORE_CHAIN_CENSUS",
    "QCORE_CONDITION_CALL_CENSUS",
    "QCORE_DERIVED_CENSUS",
    "QCORE_DESTINATION_SUFFIX_CENSUS",
    "QCORE_FORGET_USE_CENSUS",
    "QCORE_INDIRECT_CENSUS",
    "QCORE_INDIRECT_CENSUS_RECORDS",
    "QCORE_LEAK_WITNESS",
    "QCORE_MARK_CENSUS",
    "QCORE_PARENTHESISED_CALLEE_CENSUS",
    "QCORE_PROVENANCE_ROUNDS",
    "QCORE_RELATIONAL_HOME_CENSUS",
    "QCORE_RELEASE_PREMISES",
    "QCORE_RETURN_CENSUS",
    "QCORE_RETURN_FAMILY_CENSUS",
    "QCORE_ROUTE_CENSUS",
    "QCORE_SCALAR_FORM_CENSUS",
    "QCORE_STATEMENT_CENSUS",
    "QCORE_SUB_OBJECT_STORE_CENSUS",
    "QCORE_TRAVERSAL_CENSUS",
    "QCORE_TYPED_PATH_PARITY",
];

/// What one build was asked, the arguments of `build_function_cfg_with`.
#[derive(Clone, Copy)]
pub(super) struct Request<'a> {
    pub(super) tokens: &'a [Token],
    pub(super) function: &'a str,
    pub(super) contracts: &'a ResourceContracts,
    pub(super) admit_derived_returns: bool,
    pub(super) admit_reallocated_returns: bool,
    pub(super) own: Option<&'a ResourceFunctionContract>,
}

/// The thread's state a build reads, beside its arguments.
#[derive(Clone)]
struct Ambient {
    /// The analysed text, dialect, frontend request (so the target) and AST.
    source: Option<SourceIdentity>,
    /// The out slot a rule-85 validation reads tests of.
    slot: Option<(String, String)>,
    recording: Option<RecordingState>,
    attribution: bool,
    frame: bool,
    members: Option<Arc<RunMemberFacts>>,
    sync: Option<Arc<RunSyncFacts>>,
}

fn same_value<T>(left: Option<&Arc<T>>, right: Option<&Arc<T>>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

impl Ambient {
    /// The state now, or `None` where a build must not be kept or answered:
    /// a per-build sink is open, or a statement, an import or an ABI reading
    /// is under way whose state no key part holds.
    fn read() -> Option<Self> {
        let idle = enum_projection::idle()
            && transparent_union::idle()
            && handoff_direct_route::idle()
            && out_slot_rewrite::idle()
            && value_connective_route::idle()
            && crate::value_connective::idle()
            && crate::return_cast_view::idle()
            && crate::typed_source::budget::idle()
            && crate::typed_source::region::idle();
        let sink = crate::audit_ir_capture::active()
            || SINK_VARIABLES
                .iter()
                .any(|variable| std::env::var_os(variable).is_some());
        (idle && !sink).then(|| Self {
            source: source_identity(),
            slot: keep_or_deliver::validating(),
            recording: contract_dependencies::recording_state(),
            attribution: attribution::open(),
            frame: arm_obligations::frame_open(),
            members: crate::member_run_facts::installed(),
            sync: crate::sync_run_facts::installed(),
        })
    }

    fn matches(&self, other: &Self) -> bool {
        // Both destructured whole: a new part does not compile uncompared.
        let Self {
            source,
            slot,
            recording,
            attribution,
            frame,
            members,
            sync,
        } = self;
        *source == other.source
            && (check::dropped(Part::Slot) || *slot == other.slot)
            && *recording == other.recording
            && *attribution == other.attribution
            && *frame == other.frame
            && same_value(members.as_ref(), other.members.as_ref())
            && same_value(sync.as_ref(), other.sync.as_ref())
    }
}

/// The key parts a mutation test can drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))]
pub(super) enum Part {
    Tokens,
    Environment,
    Own,
    Admissions,
    Slot,
}

/// Card UNIT-FINAL-ROWS-REBUILD-CFG: the environment part of a build's key.
///
/// When a build read the environment only through named lookups (hits and
/// misses), scalars, and handled per-table whole reads, the entry is keyed by
/// [`RestrictedEnvironment`] so adding an unrelated summary for a function
/// never queried by this build still hits the cache. When a build performed an
/// unrestricted whole-map read (such as `functions`, `eq`, `serialize`,
/// `debug`), it falls back fail-closed to whole-environment equality.
enum EnvironmentKey {
    Restricted {
        snapshot: Box<RestrictedEnvironment>,
        source_assumptions: Option<Rc<BTreeMap<String, String>>>,
    },
    Whole(Rc<ResourceContracts>),
}

impl EnvironmentKey {
    fn matches(&self, contracts: &ResourceContracts) -> bool {
        match self {
            Self::Restricted {
                snapshot,
                source_assumptions,
            } => {
                snapshot.matches(contracts)
                    && source_assumptions
                        .as_ref()
                        .is_none_or(|sa| sa.as_ref() == contracts.raw_source_assumptions())
            }
            Self::Whole(env) => {
                env.shares_lookup_recorder(contracts) && env.same_declarations(contracts)
            }
        }
    }
}

/// Everything one build reads. The stream (and any whole environment or
/// `source_assumptions` map) is shared with the scope's other entries, so
/// equal ones are one allocation.
struct Inputs {
    function: String,
    tokens: Rc<Vec<Token>>,
    contracts: EnvironmentKey,
    admit_derived_returns: bool,
    admit_reallocated_returns: bool,
    own: Option<ResourceFunctionContract>,
    ambient: Ambient,
}

impl Inputs {
    fn matches(&self, request: &Request<'_>, tokens: &Rc<Vec<Token>>, ambient: &Ambient) -> bool {
        self.function == request.function
            && (check::dropped(Part::Tokens) || Rc::ptr_eq(&self.tokens, tokens))
            && (check::dropped(Part::Environment) || self.contracts.matches(request.contracts))
            && (check::dropped(Part::Admissions)
                || (self.admit_derived_returns == request.admit_derived_returns
                    && self.admit_reallocated_returns == request.admit_reallocated_returns))
            && (check::dropped(Part::Own) || self.own.as_ref() == request.own)
            && self.ambient.matches(ambient)
    }
}

/// Everything one build wrote into the thread's sinks.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Written {
    record: LayerRecord,
    attribution: attribution::Attribution,
    carried: FrameCarriage,
}

impl Written {
    fn join(&self) {
        contract_dependencies::absorb_layer(&self.record);
        attribution::absorb_layer(&self.attribution);
        arm_obligations::absorb_layer(&self.carried);
    }
}

type Built = Result<LegacyCfg, LegacyCError>;

struct Entry {
    inputs: Inputs,
    result: Built,
    written: Written,
}

/// One pass's kept builds, the last used last.
#[derive(Default)]
struct Kept {
    entries: Vec<Rc<Entry>>,
    streams: Vec<Rc<Vec<Token>>>,
    environments: Vec<Rc<ResourceContracts>>,
    source_assumptions: Vec<Rc<BTreeMap<String, String>>>,
    counts: check::Counts,
}

/// The shared copy of a value equal to the asked one, now the last used; a new
/// copy, dropping the first used beyond [`VALUES`], when none is kept.
fn shared<T>(kept: &mut Vec<Rc<T>>, same: impl Fn(&T) -> bool, copy: impl FnOnce() -> T) -> Rc<T> {
    let value = match kept.iter().position(|value| same(value)) {
        Some(at) => kept.remove(at),
        None => {
            if kept.len() == VALUES {
                kept.remove(0);
            }
            Rc::new(copy())
        }
    };
    kept.push(Rc::clone(&value));
    value
}

impl Kept {
    fn stream(&mut self, tokens: &[Token]) -> Rc<Vec<Token>> {
        shared(
            &mut self.streams,
            |kept| kept.as_slice() == tokens,
            || tokens.to_vec(),
        )
    }

    fn environment(&mut self, contracts: &ResourceContracts) -> Rc<ResourceContracts> {
        shared(
            &mut self.environments,
            |kept| kept.shares_lookup_recorder(contracts) && kept.same_declarations(contracts),
            || contracts.clone(),
        )
    }

    fn source_assumptions(
        &mut self,
        assumptions: &BTreeMap<String, String>,
    ) -> Rc<BTreeMap<String, String>> {
        shared(
            &mut self.source_assumptions,
            |kept| kept == assumptions,
            || assumptions.clone(),
        )
    }

    fn find(
        &mut self,
        request: &Request<'_>,
        tokens: &Rc<Vec<Token>>,
        ambient: &Ambient,
    ) -> Option<Rc<Entry>> {
        let at = self
            .entries
            .iter()
            .rposition(|entry| entry.inputs.matches(request, tokens, ambient))?;
        let entry = self.entries.remove(at);
        self.entries.push(Rc::clone(&entry));
        Some(entry)
    }

    fn keep(&mut self, entry: Entry) {
        self.entries.push(Rc::new(entry));
        // An entry whose stream (or whole environment, when not restricted)
        // is no longer kept is never found again.
        let Self {
            entries,
            streams,
            environments,
            ..
        } = self;
        entries.retain(|entry| {
            streams
                .iter()
                .any(|kept| Rc::ptr_eq(kept, &entry.inputs.tokens))
                && match &entry.inputs.contracts {
                    EnvironmentKey::Whole(env) => {
                        environments.iter().any(|kept| Rc::ptr_eq(kept, env))
                    }
                    EnvironmentKey::Restricted { .. } => true,
                }
        });
        if entries.len() > BUILDS {
            entries.remove(0);
        }
    }
}

thread_local! {
    /// The open pass's kept builds.
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
    /// While a build is recorded, whether it read state the key does not hold.
    static UNKEYED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// One pass over one unit. Equal builds are answered inside it only: a second
/// pass (the review-standing check, a certificate's rederivation) builds its
/// own.
#[must_use = "builds are reused while the scope is open"]
pub(super) struct Scope(Option<Kept>);

impl Scope {
    pub(super) fn open() -> Self {
        Self(KEPT.with(|kept| kept.borrow_mut().replace(Kept::default())))
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        let enclosing = self.0.take();
        let ended = KEPT.with(|kept| std::mem::replace(&mut *kept.borrow_mut(), enclosing));
        if let Some(ended) = ended {
            ended.counts.publish();
        }
    }
}

/// Note that the work on this thread read state no key part holds, or filled a
/// slot of the pass's scan cache (an equal build would write less): the build
/// being recorded, if any, is used once and not kept.
pub(crate) fn unkeyed_read() {
    UNKEYED.with(|unkeyed| {
        if unkeyed.get().is_some() {
            unkeyed.set(Some(true));
        }
    });
}

/// The enclosing sinks, set aside while one build writes into empty ones.
struct Layer(Option<(RecordLayer, attribution::Layer, Vec<FrameCarriage>)>);

impl Layer {
    fn open() -> Self {
        UNKEYED.with(|unkeyed| unkeyed.set(Some(false)));
        Self(Some((
            contract_dependencies::open_layer(),
            attribution::open_layer(),
            arm_obligations::open_layer(),
        )))
    }

    /// Put the enclosing sinks back and return what was written since, with
    /// whether every read was a key part's.
    fn close(&mut self) -> Option<(Written, bool)> {
        let (record, notes, frames) = self.0.take()?;
        let written = Written {
            carried: arm_obligations::close_layer(frames),
            attribution: attribution::close_layer(notes),
            record: contract_dependencies::close_layer(record),
        };
        let keyed = UNKEYED.with(|unkeyed| unkeyed.replace(None)) == Some(false);
        Some((written, keyed))
    }
}

impl Drop for Layer {
    /// A build that unwinds leaves what it wrote, as it would without a layer.
    fn drop(&mut self) {
        if let Some((written, _)) = self.close() {
            written.join();
        }
    }
}

/// Per-build lookup recorder guard: records every environment lookup made
/// during one CFG build and forwards the recorded log into the outer
/// environment's recorder on completion or unwind when `forward` is true.
struct LookupGuard<'a> {
    outer: &'a ResourceContracts,
    forward: bool,
    recorder: Option<Arc<LookupRecorder>>,
}

impl<'a> LookupGuard<'a> {
    fn open(outer: &'a ResourceContracts, forward: bool) -> (ResourceContracts, Self) {
        let (observed, recorder) = outer.with_lookup_recorder();
        (
            observed,
            Self {
                outer,
                forward,
                recorder: Some(recorder),
            },
        )
    }

    fn close(&mut self) -> Option<LookupLog> {
        let recorder = self.recorder.take()?;
        let log = recorder.snapshot();
        if self.forward {
            self.outer.record_lookup_log(&log);
        }
        Some(log)
    }
}

impl Drop for LookupGuard<'_> {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// Run `build` with its writes and environment lookups held apart: its result,
/// its writes (not yet joined), its lookup log, and whether it may be kept.
fn recorded(
    contracts: &ResourceContracts,
    forward_lookups: bool,
    build: impl FnOnce(&ResourceContracts) -> Built,
) -> (Built, Written, LookupLog, bool) {
    let (observed, mut lookup_guard) = LookupGuard::open(contracts, forward_lookups);
    let mut layer = Layer::open();
    let result = build(&observed);
    let (written, keyed) = layer.close().expect("the layer is closed once");
    let log = lookup_guard
        .close()
        .expect("the lookup guard is closed once");
    (result, written, log, keyed && out_slot_rewrite::idle())
}

/// The answer to `request`: an earlier equal build's in this pass, or
/// `build`'s.
pub(super) fn build(request: &Request<'_>, build: impl Fn(&ResourceContracts) -> Built) -> Built {
    let reusable = KEPT.with(|kept| kept.borrow().is_some()) && UNKEYED.with(Cell::get).is_none();
    let Some(ambient) = reusable.then(Ambient::read).flatten() else {
        return build(request.contracts);
    };
    let with = |work: &mut dyn FnMut(&mut Kept)| {
        KEPT.with(|kept| {
            if let Some(kept) = kept.borrow_mut().as_mut() {
                work(kept);
            }
        });
    };
    let mut found = None;
    let mut shared_tokens = None;
    with(&mut |kept| {
        kept.counts.asked();
        let tokens = kept.stream(request.tokens);
        found = kept.find(request, &tokens, &ambient);
        shared_tokens = Some(tokens);
    });
    if let Some(entry) = found {
        check::hit(request, &entry, &build);
        with(&mut |kept| kept.counts.hit());
        entry.written.join();
        return entry.result.clone();
    }
    let (result, written, log, keyed) = recorded(request.contracts, true, build);
    written.join();
    let Some(tokens) = shared_tokens.filter(|_| keyed) else {
        with(&mut |kept| kept.counts.unkeyed());
        return result;
    };
    let mut result_copy = Some((tokens, result.clone(), written, ambient, log));
    with(&mut |kept| {
        if let Some((tokens, result, written, ambient, log)) = result_copy.take() {
            let contracts = match request.contracts.restrict(&log) {
                Some((snapshot, read_source_assumptions)) => {
                    let source_assumptions = read_source_assumptions.then(|| {
                        kept.source_assumptions(request.contracts.raw_source_assumptions())
                    });
                    EnvironmentKey::Restricted {
                        snapshot: Box::new(snapshot),
                        source_assumptions,
                    }
                }
                None => EnvironmentKey::Whole(kept.environment(request.contracts)),
            };
            kept.keep(Entry {
                inputs: Inputs {
                    function: request.function.to_owned(),
                    tokens,
                    contracts,
                    admit_derived_returns: request.admit_derived_returns,
                    admit_reallocated_returns: request.admit_reallocated_returns,
                    own: request.own.cloned(),
                    ambient,
                },
                result,
                written,
            });
        }
    });
    result
}

/// The checking mode: compiled into test builds and `cfg-reuse-check` builds.
#[cfg(any(test, feature = "cfg-reuse-check"))]
mod check {
    use super::{Built, Entry, Part, Request, recorded};

    /// Names the file each closing scope appends its counts to.
    #[cfg(feature = "cfg-reuse-check")]
    const COUNTS_PATH: &str = "QCORE_CFG_REUSE_COUNTS";

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub(super) struct Counts {
        pub(super) asked: usize,
        pub(super) hits: usize,
        pub(super) unkeyed: usize,
    }

    impl Counts {
        pub(super) fn asked(&mut self) {
            self.asked += 1;
        }
        pub(super) fn hit(&mut self) {
            self.hits += 1;
        }
        pub(super) fn unkeyed(&mut self) {
            self.unkeyed += 1;
        }
        pub(super) fn publish(self) {
            #[cfg(test)]
            LAST.with(|last| last.set(self));
            #[cfg(feature = "cfg-reuse-check")]
            if let Some(path) = std::env::var_os(COUNTS_PATH) {
                use std::io::Write;
                let row = format!(
                    "asked {} built {} hits checked {} not kept {}\n",
                    self.asked,
                    self.asked - self.hits,
                    self.hits,
                    self.unkeyed
                );
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .and_then(|mut file| file.write_all(row.as_bytes()))
                    .expect("the reuse counts are written");
            }
        }
    }

    /// Build `entry`'s answer again and compare everything.
    pub(super) fn hit(
        request: &Request<'_>,
        entry: &Entry,
        build: &impl Fn(&super::ResourceContracts) -> Built,
    ) {
        let (result, written, _log, keyed) = recorded(request.contracts, false, build);
        let function = request.function;
        assert!(
            result == entry.result,
            "CFG reuse: a kept build of `{function}` differs from a fresh one"
        );
        assert_eq!(
            written, entry.written,
            "CFG reuse: a kept build of `{function}` recorded something else"
        );
        assert!(
            keyed,
            "CFG reuse: a build of `{function}` reads state outside its key"
        );
    }

    #[cfg(test)]
    thread_local! {
        /// The counts of the last scope closed on this thread.
        pub(super) static LAST: std::cell::Cell<Counts> =
            const { std::cell::Cell::new(Counts { asked: 0, hits: 0, unkeyed: 0 }) };
        /// The key part the mutation test drops.
        pub(super) static DROPPED: std::cell::Cell<Option<Part>> =
            const { std::cell::Cell::new(None) };
    }

    pub(super) fn dropped(part: Part) -> bool {
        #[cfg(test)]
        return DROPPED.with(std::cell::Cell::get) == Some(part);
        #[cfg(not(test))]
        {
            let _ = part;
            false
        }
    }
}

#[cfg(not(any(test, feature = "cfg-reuse-check")))]
mod check {
    use super::{Built, Entry, Part, Request};

    #[derive(Default)]
    pub(super) struct Counts;

    impl Counts {
        pub(super) fn asked(&mut self) {}
        pub(super) fn hit(&mut self) {}
        pub(super) fn unkeyed(&mut self) {}
        pub(super) fn publish(self) {}
    }

    pub(super) fn hit(_: &Request<'_>, _: &Entry, _: &impl Fn(&super::ResourceContracts) -> Built) {
    }

    pub(super) fn dropped(_: Part) -> bool {
        false
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_cfg_reuse.rs"]
mod tests;
