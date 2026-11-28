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

//! Card FB-LEDGER-LOG-ARGUMENT-ORDER (gateway rule 92, route T). The real
//! Fluent Bit `046accf6` log sites pass a name getter's call
//! (`flb_output_name(..)` / `flb_input_name(..)`) beside unsequenced field
//! reads in `flb_log_print`'s arguments, and route T refuses that argument
//! list before rule 92 reads anything.
//!
//! The first test is the probe: route T's refusal at base on every real
//! site, pinned before any semantic change. The sites are
//! `src/flb_input_chunk.c:66-92` (both helpers whole), `sb.c:262-290`
//! (`sb_append_chunk_to_segregated_backlog` whole), `sb.c:228-238` (the
//! exact statement inside its list loop, which route T does not read), and
//! `flb_input_chunk_set_limits` / `flb_input_chunk_protect` whole and
//! verbatim from the FB-MBL-PINNED-BODIES fixture
//! (`tests/fixtures/fb_046accf6/mem_buf_limit_bodies.c`, the pinned build's
//! preprocessed text, SHA-256 `75c9e2c2…`).

use super::*;

/// Route T's refusal of an opaque call beside unsequenced operands.
const UNSEQUENCED: &str = "unsequenced call/read operands require an explicit ordering model";

const BODIES: &str = include_str!("../fixtures/fb_046accf6/mem_buf_limit_bodies.c");

/// What the pinned bodies name, with the pinned headers' types (`size_t`,
/// `ssize_t` and `off_t` as Clang's predefined types so the unit reads the
/// same on LLP64); FB-MBL-PINNED-BODIES' prelude.
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ssize_t;
typedef __PTRDIFF_TYPE__ off_t;
typedef unsigned long long uint64_t;
struct cio_chunk;
struct cmt_counter;
struct flb_metrics;
struct flb_sp;
struct flb_chunk_trace;
struct cio_ctx { size_t total_chunks_up; size_t max_chunks_up; };
struct flb_config { int is_running; int is_ingestion_active; int is_shutting_down; void *stream_processor_ctx; };
struct flb_storage_input { int type; struct cio_ctx *cio; };
struct flb_input_plugin { char *name; };
struct flb_input_instance {
    int flags; int log_level; int log_suppress_interval; char *tag; int tag_len; char *name;
    int routable; int storage_type; size_t mem_chunks_size; size_t mem_buf_limit;
    int mem_buf_status; int storage_buf_status; int rate_gate_status;
    void *storage; struct flb_input_plugin *p; struct flb_config *config;
    struct flb_metrics *metrics; struct cmt_counter *cmt_records; struct cmt_counter *cmt_bytes;
    struct cmt_counter *cmt_memrb_dropped_chunks; struct cmt_counter *cmt_memrb_dropped_bytes;
};
struct flb_input_chunk {
    int event_type; int total_records; int added_records; off_t stream_off;
    struct flb_chunk_trace *trace; struct cio_chunk *chunk;
};
size_t flb_input_chunk_total_size(struct flb_input_instance *in);
int flb_input_chunk_is_mem_overlimit(struct flb_input_instance *i);
int flb_input_chunk_is_storage_overlimit(struct flb_input_instance *i);
void flb_input_rate_gate_maybe_resume(struct flb_input_instance *ins);
int flb_input_rate_gate_protect(struct flb_input_instance *ins);
int flb_input_resume(struct flb_input_instance *ins);
int flb_input_pause(struct flb_input_instance *ins);
int flb_log_check(int l);
void flb_log_print(int type, const char *file, int line, const char *fmt, ...);
const char *flb_input_name(struct flb_input_instance *ins);
int flb_log_check_level(int level_set, int msg_level);
int flb_log_suppress_check(int log_suppress_interval, const char *fmt, ...);
int memrb_input_chunk_release_space(struct flb_input_instance *ins, size_t required_space,
                                    size_t *dropped_chunks, size_t *dropped_bytes);
uint64_t cfl_time_now();
int cmt_counter_add(struct cmt_counter *counter, uint64_t timestamp, double val,
                    int labels_count, char **label_vals);
int flb_input_paused(struct flb_input_instance *i);
void *memchr(const void *s, int c, size_t n);
size_t strnlen(const char *string, size_t maxlen);
size_t strlen(const char *s);
struct flb_input_chunk *input_chunk_get(struct flb_input_instance *in, int event_type,
                                        const char *tag, int tag_len, size_t chunk_size,
                                        int *set_down);
ssize_t flb_input_chunk_get_size(struct flb_input_chunk *ic);
int flb_input_chunk_is_up(struct flb_input_chunk *ic);
int cio_chunk_up_force(struct cio_chunk *ch);
ssize_t flb_input_chunk_get_real_size(struct flb_input_chunk *ic);
int flb_mp_count_log_records(const void *data, size_t bytes);
void flb_chunk_trace_do_input(struct flb_input_chunk *trace);
void update_logs_tag_records_metrics(struct flb_input_instance *in, uint64_t ts, size_t records,
                                     const char *tag, size_t tag_len);
void flb_input_rate_update(struct flb_input_instance *ins, uint64_t timestamp, size_t records,
                           size_t bytes);
int flb_metrics_sum(int id, size_t val, struct flb_metrics *metrics);
void flb_filter_do(struct flb_input_chunk *ic, const void *data, size_t bytes, void **out_data,
                   size_t *out_bytes, const char *tag, int tag_len, struct flb_config *config);
int flb_input_chunk_write(void *data, const char *buf, size_t len);
void flb_free(void *ptr);
int cio_chunk_tx_rollback(struct cio_chunk *ch);
int cio_chunk_down(struct cio_chunk *ch);
ssize_t cio_chunk_get_content_size(struct cio_chunk *ch);
int cio_chunk_lock(struct cio_chunk *ch);
int flb_input_chunk_destroy(struct flb_input_chunk *ic, int del);
int cio_chunk_get_content(struct cio_chunk *ch, char **buf, size_t *size);
int flb_sp_do(struct flb_sp *sp, struct flb_input_instance *in, const char *tag, int tag_len,
              const char *buf_data, size_t buf_size);
int cio_chunk_is_up(struct cio_chunk *ch);
void flb_input_chunk_update_output_instances(struct flb_input_chunk *ic, ssize_t chunk_size);
int flb_chunk_trace_pre_output(struct flb_chunk_trace *trace);
";

/// The callees `set_limits` and `protect` name.
const PINNED_CALLS: &[&str] = &[
    "flb_input_chunk_total_size",
    "flb_input_chunk_is_mem_overlimit",
    "flb_input_chunk_is_storage_overlimit",
    "flb_input_rate_gate_maybe_resume",
    "flb_input_rate_gate_protect",
    "flb_input_resume",
    "flb_input_pause",
    "flb_log_check",
    "flb_log_print",
    "flb_input_name",
];

const PINNED_RECORDS: &[&str] = &[
    "flb_input_instance",
    "flb_storage_input",
    "flb_config",
    "flb_input_chunk",
    "cio_ctx",
    "flb_input_plugin",
];

fn pinned_signature(function: &str) -> (&'static str, &'static [&'static str]) {
    match function {
        "flb_input_chunk_set_limits" => (SIZE_T, &["struct flb_input_instance *"]),
        "flb_input_chunk_protect" => ("int", &["struct flb_input_instance *", SIZE_T]),
        other => panic!("no pinned body {other}"),
    }
}

/// Route T at base over a pinned body, under rule 92's node admission.
fn import_pinned_at_base(function: &str) -> Result<SourceSummary, String> {
    let (result, types) = pinned_signature(function);
    let source = format!("{PRELUDE}{BODIES}");
    let results = import_source_functions_admitting(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "046accf6",
        &[function],
        &SourceImportProfile {
            records: PINNED_RECORDS,
            sizeof_types: T_SIZEOF,
            signature_constraints: &[(function, result, types)],
            restricted_calls: PINNED_CALLS,
        },
        &LEDGER_ADMISSION,
    )
    .expect("unit admitted");
    match results.into_iter().next() {
        Some(SourceResult::Summary(summary)) => Ok(summary),
        Some(SourceResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("no result"),
    }
}

#[test]
fn probe_route_t_refuses_every_real_log_site_at_base() {
    if !clang_available() {
        return;
    }
    let output = ["struct flb_output_instance *", SIZE_T];
    // `src/flb_input_chunk.c:66-92`, both helpers whole (`:70-72`, `:83-85`).
    for function in [
        "flb_input_chunk_output_size_subtract",
        "input_chunk_output_size_add",
    ] {
        assert_eq!(
            import(HELPERS, function, "void", &output, &["flb_output_instance"]).err(),
            Some(UNSEQUENCED.into()),
            "{function}"
        );
    }
    // `sb.c:262-290` whole (the log at `:278-282`), and the statement at
    // `sb.c:228-238` (the log at `:229-233`) as its loop iteration.
    assert_eq!(
        import(
            &append("", SB_CHARGE, ""),
            "sb_append",
            "int",
            APPEND_TYPES,
            SB_RECORDS
        )
        .err(),
        Some(UNSEQUENCED.into())
    );
    assert_eq!(
        import(
            &remove(SB_DISCHARGE),
            "sb_remove_match",
            "void",
            REMOVE_TYPES,
            SB_RECORDS
        )
        .err(),
        Some(UNSEQUENCED.into())
    );
    // The two pinned mem_buf_limit bodies, whole and verbatim.
    for function in ["flb_input_chunk_set_limits", "flb_input_chunk_protect"] {
        assert_eq!(
            import_pinned_at_base(function).err(),
            Some(UNSEQUENCED.into()),
            "{function}"
        );
    }
}
