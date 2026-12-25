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

//! CONDVAR-RETAINER-PATHS through the audit's own naming: `sync_prepass` names
//! every file by its absolute path. A `pthread_cond_destroy` whose thread
//! still runs is not in the run's facts; the same program with a thread that
//! cannot use the condvar is.

use std::path::{Path, PathBuf};

use qcore_audit::compile_db::CompileEntry;
use qcore_audit::sync_prepass::run_for_entries;

const PROGRAM: &str = r#"
struct box {
    pthread_mutex_t mutex;
    pthread_cond_t cond;
    int done;
};
struct engine { void *data; };

static void storage_worker(void *data)
{
    struct box *b = data;

    b->done = 1;
}

static void idle_worker(void *data)
{
    int i = 0;

    (void) data;
    while (i < 100) {
        i++;
    }
}

void test_case(void)
{
    pthread_t tid;
    struct engine e;
    struct box b;

    pthread_cond_init(&b.cond, NULL);
    e.data = &b;
    mk_utils_worker_spawn(WORKER, &b, &tid);
    unlink("fixture.log");
    pthread_cond_destroy(&b.cond);
}

TEST_LIST = {
    { "case", test_case },
    { NULL, NULL }
};
"#;

/// Whether the run's facts admit the destroy, for `file` under `directory`.
fn admitted(directory: &Path, file: PathBuf, worker: &str) -> bool {
    let path = directory.join(&file);
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("the fixture directory");
    std::fs::write(&path, PROGRAM.replace("WORKER", worker)).expect("the fixture");
    let module = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv"
    ));
    let contracts = qcore_contract::contract_loader::load_resource_contract_sources(
        &std::collections::BTreeMap::from([("libc/pthread_sync.qv".into(), module.into())]),
    )
    .expect("the module loads");
    let entry = CompileEntry {
        directory: directory.to_owned(),
        command: "cc -c case.c".into(),
        file,
    };
    let prepass = run_for_entries(&[entry], &contracts).expect("the pre-pass runs");
    assert!(prepass.thread_sync_sites > 0);
    prepass
        .facts
        .thread_sync_pairs()
        .iter()
        .any(|(_, callee)| callee == "pthread_cond_destroy")
}

#[test]
fn a_destroy_with_its_thread_running_is_not_a_run_fact() {
    let directory = std::env::temp_dir().join(format!("sync-retention-{}", std::process::id()));
    for file in ["tests/runtime/in_tail.c", "tests/internal/other.c"] {
        for name in [PathBuf::from(file), directory.join(file)] {
            assert!(
                !admitted(&directory, name.clone(), "storage_worker"),
                "{} admits the destroy under a running thread",
                name.display()
            );
            assert!(
                admitted(&directory, name.clone(), "idle_worker"),
                "{} refuses a thread that cannot use the condvar",
                name.display()
            );
        }
    }
    std::fs::remove_dir_all(&directory).expect("the fixture is removed");
}
