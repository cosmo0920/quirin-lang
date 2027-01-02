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

//! Instrumented **seven-way census** of `release_site`'s site premises (card
//! **FQ-65**, follow-up `RELEASE-SITE-PREMISES-PARTIALLY-INSTRUMENTED`).
//!
//! # What this module is, and what it is not
//!
//! It is a **measurement**, not a rule. [`record`] is handed the blocker list
//! [`super::site_premise_blockers`] already computed, after the decision is
//! fixed, as borrowed values it cannot mutate; nothing reads what it writes.
//! It moves no verdict, admits nothing and refuses nothing.
//!
//! The whole module, and its two call sites, are behind the off-by-default
//! cargo feature `release-premise-census`, on the `provenance-rounds-census`
//! precedent: with the feature off none of this code exists in the compiled
//! crate.
//!
//! Before this card the published census counted three of the seven premises
//! (wave 35's temporary instrumentation, re-derived by
//! JOINED-PROVENANCE-CALL-FRAMES), so a site blocked by `contained`,
//! `field_links` or `conditional_replacements` was indistinguishable from one
//! still blocked by naming. Every record here carries the **whole** blocker
//! set, in the conjunction's order.
use std::cell::RefCell;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use super::SitePremise;

/// One reached site-premise gate.
#[derive(Clone, Debug, serde::Serialize)]
pub struct PremiseVisit {
    /// Ordinal of this record in the stream, so a re-run can be diffed.
    pub seq: u64,
    /// The function whose joined provenance this thread derived last: the one
    /// whose transfer is visiting the release.
    pub function: String,
    /// Whether `function`'s entry-reachable CFG is cyclic — i.e., whether
    /// `legacy_joined_provenance::derive` ran its cyclic fixed-point arm
    /// (`true`) rather than its acyclic topological pass (`false`).
    /// Card `JPC-PREMISE-CENSUS-BLIND-TO-CYCLICITY`.
    pub cyclic: bool,
    /// The released identity and the plain name it is released through.
    pub site: usize,
    pub source: String,
    /// Every premise that refuses, in `SitePremise::ALL`'s order. Empty when
    /// every premise passes and the conditional release settles.
    pub blockers: Vec<&'static str>,
}

static SINK: Mutex<Option<Option<BufWriter<File>>>> = Mutex::new(None);
static SEQ: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static FUNCTION: RefCell<(String, bool)> = const { RefCell::new((String::new(), false)) };
}

/// The environment variable that turns collection on and names the file the
/// records are streamed to as JSON lines. This, together with the
/// `release-premise-census` cargo feature, is the census's whole entry point.
pub const CENSUS_PATH_VARIABLE: &str = "QCORE_RELEASE_PREMISES";

/// Note the function whose provenance is being derived and whether its
/// entry-reachable CFG is cyclic, so that the visits its transfer makes carry
/// both its name and the arm (`cyclic` vs acyclic) that produced the facts.
pub(super) fn enter(function: &str, cyclic: bool) {
    if std::env::var_os(CENSUS_PATH_VARIABLE).is_none() {
        return;
    }
    FUNCTION.with(|current| {
        let mut slot = current.borrow_mut();
        function.clone_into(&mut slot.0);
        slot.1 = cyclic;
    });
}

/// Record one reached site-premise gate. A no-op unless
/// [`CENSUS_PATH_VARIABLE`] names a writable path; a census that cannot write
/// is **silent rather than fatal**, because it must not be able to change what
/// an audit run does.
pub(super) fn record(site: usize, source: &str, blockers: &[SitePremise]) {
    if std::env::var_os(CENSUS_PATH_VARIABLE).is_none() {
        return;
    }
    let (function, cyclic) = FUNCTION.with(|current| current.borrow().clone());
    let visit = PremiseVisit {
        seq: SEQ.fetch_add(1, Ordering::Relaxed),
        function,
        cyclic,
        site,
        source: source.to_owned(),
        blockers: blockers.iter().map(|premise| premise.name()).collect(),
    };
    let Ok(mut guard) = SINK.lock() else {
        return;
    };
    let opened = guard.get_or_insert_with(|| {
        let path = std::env::var_os(CENSUS_PATH_VARIABLE)?;
        File::create(path).ok().map(BufWriter::new)
    });
    let Some(writer) = opened.as_mut() else {
        return;
    };
    if let Ok(line) = serde_json::to_string(&visit) {
        let _ = writeln!(writer, "{line}");
        let _ = writer.flush();
    }
}
