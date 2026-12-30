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

//! Native runs of `source.task-mutex.v1`'s emitted programs: allocation and
//! creation failure injection, a plain or ASan/UBSan build, and the pthread
//! binding of the C11 mutex that ThreadSanitizer needs.

#[cfg(target_os = "windows")]
#[path = "windows_c.rs"]
mod windows_c;

#[cfg(target_os = "linux")]
#[path = "thread_sanitizer.rs"]
pub mod thread_sanitizer;

/// One native run. `failing` is the ordinal of the allocation or of the
/// creation that is made to fail.
#[derive(Clone, Copy, Debug)]
pub enum Failing {
    Nothing,
    Allocation(usize),
    Creation(usize),
}

/// The harness's hooks: counted allocation and creation, each refusing one
/// chosen attempt. `instrumented` is the program with its observation sink.
pub fn injected(instrumented: &str, failing: Failing) -> String {
    let (allocation, creation) = match failing {
        Failing::Nothing => (0, 0),
        Failing::Allocation(n) => (n, 0),
        Failing::Creation(n) => (0, n),
    };
    // The hooks are macros the program's own defaults yield to. The creation
    // hook expands inside the program, where the thread API is declared.
    let hooks = format!(
        "#include <stdlib.h>\n\
         static int harness_allocations;\n\
         static int harness_creations;\n\
         static void *harness_malloc(size_t size) {{\n\
         return ++harness_allocations == {allocation} ? NULL : malloc(size);\n}}\n\
         #define QCORE_BUFFER_MALLOC harness_malloc\n\
         #define QCORE_TASK_CREATE(thread, worker, argument) \\\n\
         (++harness_creations == {creation} ? thrd_error : thrd_create((thread), (worker), (argument)))\n"
    );
    format!("{hooks}{instrumented}")
}

#[cfg(not(target_os = "windows"))]
pub fn native(program: &str, sanitized: bool) -> Vec<String> {
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let directory = std::env::temp_dir().join(format!(
        "qcore-task-mutex-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).unwrap();
    let (source, binary) = (directory.join("program.c"), directory.join("program"));
    std::fs::write(&source, program).unwrap();
    let mut compiler =
        Command::new(std::env::var("QCORE_CLANG").unwrap_or_else(|_| "cc".to_owned()));
    compiler.args([
        "-std=c11",
        "-Wall",
        "-Wextra",
        "-Werror",
        "-pedantic",
        "-pthread",
    ]);
    if sanitized {
        compiler.args([
            "-g",
            "-O0",
            "-fsanitize=address,undefined",
            "-fno-omit-frame-pointer",
        ]);
        #[cfg(target_os = "linux")]
        {
            let binding = directory.join("asan_pthread_binding.h");
            std::fs::write(&binding, thread_sanitizer::PTHREAD_BINDING).unwrap();
            compiler.arg("-include").arg(binding);
        }
    } else {
        compiler.arg("-O2");
    }
    let compiled = compiler
        .arg(&source)
        .arg("-o")
        .arg(&binary)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = Command::new(&binary)
        .env(
            "ASAN_OPTIONS",
            if cfg!(target_os = "linux") {
                "detect_leaks=1:halt_on_error=1"
            } else {
                "detect_leaks=0:halt_on_error=1"
            },
        )
        .env("UBSAN_OPTIONS", "halt_on_error=1:print_stacktrace=1")
        .output()
        .unwrap();
    std::fs::remove_dir_all(&directory).unwrap();
    assert!(
        run.status.success() && run.stderr.is_empty(),
        "{:?}\n{}",
        run.status,
        String::from_utf8_lossy(&run.stderr)
    );
    String::from_utf8(run.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

#[cfg(target_os = "windows")]
pub fn native(program: &str, sanitized: bool) -> Vec<String> {
    if sanitized {
        eprintln!("no sanitizer run on this host; the plain run stands alone");
    }
    let output = windows_c::run(program, None, &[]);
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// ThreadSanitizer's runtime intercepts `pthread_mutex_lock` and has no
/// `mtx_lock` interceptor, as `tests/support/thread_sanitizer.rs` records for
/// `thrd_create`. Unbound, it sees no C11 lock and reports every locked access
/// of these programs, so a row binds the C11 mutex to the pthread one. The
/// emitted text is unchanged below the binding.
#[cfg(target_os = "linux")]
#[allow(dead_code)]
pub const MUTEX_BINDING: &str = r#"
#include <pthread.h>
#include <threads.h>
_Static_assert(sizeof(mtx_t) >= sizeof(pthread_mutex_t), "mtx_t holds a pthread mutex");
_Static_assert(_Alignof(mtx_t) >= _Alignof(pthread_mutex_t), "mtx_t aligns a pthread mutex");
#define mtx_init(m, kind) \
    ((void)(kind), pthread_mutex_init((pthread_mutex_t *)(void *)(m), NULL) ? thrd_error : thrd_success)
#define mtx_lock(m) (pthread_mutex_lock((pthread_mutex_t *)(void *)(m)) ? thrd_error : thrd_success)
#define mtx_unlock(m) (pthread_mutex_unlock((pthread_mutex_t *)(void *)(m)) ? thrd_error : thrd_success)
#define mtx_destroy(m) ((void)pthread_mutex_destroy((pthread_mutex_t *)(void *)(m)))
"#;
