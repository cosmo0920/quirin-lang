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

//! Card AUDIT-SLOT-STALL-STOPS-CPU-BOUND-PREPASS: the 10q census reports its
//! stages and each finished C5 test root to an installed progress sink, and
//! the notes change nothing it decides.
//!
//! One test, in its own binary, because the sink is process-wide and is
//! installed once: the negative control (no sink, no note) runs first, then
//! the positive one (a sink, the notes, the same site decisions).

use std::sync::Mutex;

use qcore_c_gateway::census_progress;
use std::collections::BTreeMap;

use qcore_c_gateway::thread_entry_census::CensusFile;
use qcore_contract::contract_loader::load_resource_contract_sources;
use quirin_source_analysis::condvar_join_census::{census, fluent_bit_sync_with_contracts};
use quirin_source_analysis::loop_owner_census::FLUENT_BIT_HOPS;

static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn sink(text: &str) {
    NOTES.lock().unwrap().push(text.to_owned());
}

/// A miniature of a Fluent Bit runtime test: `start` spawns the worker,
/// `test_one` waits for its publication and joins it through `stop`.
const LIBRARY: &str = r#"
struct engine { pthread_t worker; void *data; };

static void engine_worker(void *data)
{
    publish(data);
}

int start(struct engine *e, void *arg)
{
    pthread_t tid;
    int ret;

    ret = mk_utils_worker_spawn(engine_worker, arg, &tid);
    if (ret == -1) {
        return -1;
    }
    e->worker = tid;
    return 0;
}

int stop(struct engine *e)
{
    int ret;
    pthread_t tid;

    tid = e->worker;
    ret = pthread_join(tid, NULL);
    return ret;
}
"#;

const TEST: &str = r#"
struct box {
    pthread_mutex_t mutex;
    pthread_cond_t cond;
    int done;
    int result;
};

void publish(void *data)
{
    struct box *b = data;

    pthread_mutex_lock(&b->mutex);
    b->result = 42;
    b->done = 1;
    pthread_cond_signal(&b->cond);
    pthread_mutex_unlock(&b->mutex);
}

void test_one(void)
{
    int ret;
    struct engine e;
    struct box b = {0};

    pthread_mutex_init(&b.mutex, NULL);
    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    ret = start(&e, &b);
    pthread_mutex_lock(&b.mutex);
    while (!b.done) {
        pthread_cond_wait(&b.cond, &b.mutex);
    }
    use(b.result);
    pthread_mutex_unlock(&b.mutex);
    ret = stop(&e);
    if (ret != 0) {
        exit(1);
    }
    pthread_cond_destroy(&b.cond);
    pthread_mutex_destroy(&b.mutex);
}

TEST_LIST = {
    { "one", test_one },
    { NULL, NULL }
};
"#;

fn decisions() -> String {
    let files = [
        CensusFile {
            path: "src/flb_lib.c".into(),
            text: LIBRARY.into(),
        },
        CensusFile {
            path: "tests/runtime/in_tail.c".into(),
            text: TEST.into(),
        },
    ];
    let stdlib = load_resource_contract_sources(&BTreeMap::from([(
        "libc/stdlib.qv".to_owned(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../providers/quirin-provider-libc/contracts/libc/stdlib.qv"
        ))
        .to_owned(),
    )]))
    .expect("libc/stdlib.qv loads");
    let tables = fluent_bit_sync_with_contracts(
        "libc/pthread_sync.qv",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv"
        )),
        Some(&stdlib),
    )
    .expect("the six thread-sync roles are declared");
    let census = census(&files, &FLUENT_BIT_HOPS, &tables);
    assert!(
        !census.releases.is_empty(),
        "the fixture's test root reaches a release, so C5 runs it"
    );
    format!("{:?}", census.site_decisions())
}

#[test]
fn the_census_reports_its_stages_and_roots_and_decides_the_same() {
    // Negative control: no sink, so no note and no text built.
    assert!(!census_progress::installed());
    let without = decisions();
    assert!(NOTES.lock().unwrap().is_empty());

    // Positive control: with a sink, the stages and the one root are noted.
    census_progress::install(sink);
    assert!(census_progress::installed());
    let with = decisions();
    let notes = NOTES.lock().unwrap().clone();
    for expected in [
        "10q census: begin, 2 file(s)",
        "thread-entry census: read",
        "10q census: C5 begin, 1 test root(s)",
        "10q census: C5 root done 1/1 test_one",
        "10q census: entries and lifecycle read",
        "10q census: read,",
    ] {
        assert!(
            notes.iter().any(|note| note.contains(expected)),
            "no note containing {expected:?} in {notes:#?}"
        );
    }
    // The notes are evidence of progress only: the decisions are unchanged.
    assert_eq!(without, with);
}
