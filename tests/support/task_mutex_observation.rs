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

//! Format the typed events of `source.task-mutex.v1`'s emitted program as
//! `qcore_core::task_mutex_c_emit::interpret_task_mutex`'s lines. An event of
//! any other kind aborts, so the comparison sees every logged event.

pub fn instrument(source: &str) -> String {
    format!("{DECLARATION}\n{source}\n{SINK}")
}

const DECLARATION: &str = r#"
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
struct qcore_diagnostic_event;
static void observe_task_mutex(const struct qcore_diagnostic_event *event);
#define QCORE_DIAGNOSTIC_SINK(event_pointer) observe_task_mutex(event_pointer)
#define QCORE_DIAGNOSTIC_THRESHOLD QCORE_LOG_TRACE
"#;

const SINK: &str = r#"
static void observe_task_mutex(const struct qcore_diagnostic_event *event)
{
    const uint64_t a = event->subject, b = event->related;
    const int64_t v = event->value;
    switch (event->kind) {
    case QCORE_DIAG_RESOURCE_ACQUIRE:
        (void)printf("acquire %" PRIu64 " %" PRIu64 " %" PRId64 "\n", a, b, v); return;
    case QCORE_DIAG_RESOURCE_ACQUIRE_FAILED:
        (void)printf("acquire-failed %" PRIu64 "\n", a); return;
    case QCORE_DIAG_RESOURCE_READ:
        (void)printf("read %" PRIu64 " %" PRIu64 " %" PRId64 "\n", a, b, v); return;
    case QCORE_DIAG_RESOURCE_WRITE:
        (void)printf("write %" PRIu64 " %" PRIu64 " %" PRId64 "\n", a, b, v); return;
    case QCORE_DIAG_RESOURCE_RELEASE:
        (void)printf("drop %" PRIu64 " %" PRIu64 "\n", a, b); return;
    case QCORE_DIAG_TASK_SPAWN:
        (void)printf("spawn %" PRIu64 " %" PRIu64 "\n", a, b); return;
    case QCORE_DIAG_TASK_CREATE_FAILED:
        (void)printf("create-failed %" PRIu64 "\n", a); return;
    case QCORE_DIAG_TASK_JOIN:
        (void)printf("join %" PRIu64 " %" PRIu64 "\n", a, b); return;
    case QCORE_DIAG_TASK_RESULT:
        if (event->name == NULL) abort();
        if (event->name[0] == 'u') (void)printf("result %" PRIu64 " unit\n", a);
        else if (event->name[0] == 'i')
            (void)printf("result %" PRIu64 " i32 %" PRId64 "\n", a, v);
        else (void)printf("result %" PRIu64 " error %s\n", a, event->name);
        return;
    case QCORE_DIAG_MUTEX_CREATE: (void)printf("create %" PRIu64 "\n", a); return;
    case QCORE_DIAG_MUTEX_LOCK:
        (void)printf("lock %" PRIu64 " %" PRIu64 "\n", a, b); return;
    case QCORE_DIAG_MUTEX_UNLOCK: (void)printf("unlock %" PRIu64 "\n", a); return;
    case QCORE_DIAG_MUTEX_DESTROY: (void)printf("destroy-mutex %" PRIu64 "\n", a); return;
    case QCORE_DIAG_INVARIANT_OPEN: (void)printf("open %" PRIu64 "\n", a); return;
    case QCORE_DIAG_INVARIANT_CLOSE: (void)printf("close %" PRIu64 "\n", a); return;
    default: abort();
    }
}
"#;
