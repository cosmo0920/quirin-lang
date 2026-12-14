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

//! Card **AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS**: progress notes from
//! inside the whole-program `10p`/`10q` censuses.
//!
//! The censuses run for a long time on one program without any I/O, so a
//! supervisor that counts I/O as progress (`scripts/gate_slot.py`'s stall
//! deadline) saw nothing between the sync pre-pass's begin and end. Each
//! census stage and each finished C5 test root or spawned entry now calls
//! [`note`]; a caller that wants the notes (the audit route's
//! `route_progress`) installs one sink with [`install`]. With no sink
//! installed, [`note`] does not even build its text, so the censuses'
//! results and every other output are unchanged: a note is evidence of
//! progress only, and nothing reads it back.

use std::sync::OnceLock;

static SINK: OnceLock<fn(&str)> = OnceLock::new();

/// Install the process-wide sink for census notes. The first sink wins; a
/// later call is ignored.
pub fn install(sink: fn(&str)) {
    let _ = SINK.set(sink);
}

/// Whether a sink is installed.
#[must_use]
pub fn installed() -> bool {
    SINK.get().is_some()
}

/// Pass one note to the sink, if any. `text` runs only when a sink is
/// installed.
pub fn note(text: impl FnOnce() -> String) {
    if let Some(sink) = SINK.get() {
        sink(&text());
    }
}
