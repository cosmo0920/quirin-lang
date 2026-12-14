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

//! Card AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS: the route's progress file.
//!
//! One test, in its own binary, because progress is process-wide and never
//! turned off: before it is on, an event writes nothing and installs no
//! census sink (negative control); with only the file on (no standard-error
//! lines), a route event and a census note each rewrite the file (positive
//! control), which is what `scripts/gate_slot.py` watches.

use qcore_audit::route_progress;
use qcore_c_gateway::census_progress;

#[test]
fn the_progress_file_is_rewritten_by_route_events_and_census_notes() {
    let directory =
        std::env::temp_dir().join(format!("qcore-route-progress-file-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let file = directory.join("progress");

    // Negative control: progress is off, so nothing is written or installed.
    route_progress::enable_with(false, None);
    assert!(!route_progress::enabled());
    route_progress::note("sync pre-pass: off");
    census_progress::note(|| "10q census: off".to_owned());
    assert!(!census_progress::installed());
    assert!(!file.exists());

    // Positive control: the file alone turns progress on.
    route_progress::enable_with(false, Some(file.clone()));
    assert!(route_progress::enabled());
    assert!(census_progress::installed());
    route_progress::note("sync pre-pass: 10q condvar-join census begin");
    let first = std::fs::read_to_string(&file).unwrap();
    assert!(
        first.starts_with("progress: [") && first.ends_with("10q condvar-join census begin\n"),
        "{first:?}"
    );
    census_progress::note(|| "10q census: C5 root done 1/1 test_one in 0.0s".to_owned());
    let second = std::fs::read_to_string(&file).unwrap();
    assert!(
        second.ends_with("10q census: C5 root done 1/1 test_one in 0.0s\n"),
        "{second:?}"
    );
    std::fs::remove_dir_all(&directory).unwrap();
}
