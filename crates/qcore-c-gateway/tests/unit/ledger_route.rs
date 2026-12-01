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

//! Card FB-LEDGER-ROUTE-WIRING: the declared ledger route over rule 92's own
//! fixtures. Each reading kind certifies what rule 92's tests certify on the
//! same text (r96's helpers, r103's pinned iteration, r88/r102's verbatim
//! `mem_buf_limit` bodies), refuses their mutation controls with rule 92's
//! exact refusal, and maps to `Safe` / `Unknown` only
//! (`QCore.LedgerRoute.verdict_vectors`).

use super::*;
use crate::legacy_c::CCompilerDialect;
use crate::test_support::clang_available;

const SIZE_MAX: &str = "18446744073709551615";

/// `size_t` as Clang spells it on the host (LLP64 on Windows).
const SIZE_T: &str = if cfg!(windows) {
    "unsigned long long"
} else {
    "unsigned long"
};

const MBL_CALLS: &str = r#"["flb_input_chunk_total_size", "flb_input_chunk_is_mem_overlimit",
  "flb_input_chunk_is_storage_overlimit", "flb_input_rate_gate_maybe_resume", "flb_input_rate_gate_protect",
  "flb_input_resume", "flb_input_pause", "flb_log_check", "flb_log_print", "flb_input_name"]"#;

/// `src/flb_output.c:1321-1328` at `046accf6`, in its own unit.
const OUTPUT_NAME: &str = "\
struct flb_output_instance { char *alias; char *name; };
const char *flb_output_name(struct flb_output_instance *ins)
{
    if (ins->alias) {
        return ins->alias;
    }

    return ins->name;
}
";

/// `src/flb_input.c:1143-1150` at `046accf6`, in its own unit.
const INPUT_NAME: &str = "\
struct flb_input_instance { char *alias; char *name; };
const char *flb_input_name(struct flb_input_instance *ins)
{
    if (ins->alias) {
        return ins->alias;
    }

    return ins->name;
}
";

/// r96's `fs_chunks_size` helpers (`flb_input_chunk.c:66-92`, the log
/// statement as `flb_log.h:259-261` expands it).
const HELPERS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct flb_output_instance { int id; size_t fs_chunks_size; };
int flb_log_check(int level);
void flb_log_print(int type, const char *file, int line, const char *fmt, ...);
const char *flb_output_name(struct flb_output_instance *in);
void flb_input_chunk_output_size_subtract(struct flb_output_instance *o_ins,
                                          size_t bytes)
{
    if (bytes > o_ins->fs_chunks_size) {
        if (flb_log_check(2)) flb_log_print(2, 0, 0, \"underflow %s %zu %zu\",
                 flb_output_name(o_ins), o_ins->fs_chunks_size, bytes);
        o_ins->fs_chunks_size = 0;
        return;
    }

    o_ins->fs_chunks_size -= bytes;
}
";

/// r103's pinned iteration, verbatim, with its prelude (`ledger_loop_sites`).
const SB_REMOVE: &str = include_str!("../fixtures/fb_046accf6/sb_remove_chunk.c");
const SB_PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
struct mk_list
{
    struct mk_list *prev, *next;
};
struct cio_chunk;
struct cio_stream;
struct flb_output_instance { int id; size_t fs_backlog_chunks_size; };
struct sb_out_chunk {
    struct cio_chunk *chunk;
    struct cio_stream *stream;
    size_t size;
    struct mk_list _head;
};
struct sb_out_queue {
    struct flb_output_instance *ins;
    struct mk_list chunks;
    struct mk_list _head;
};
int flb_log_check(int l);
void flb_log_print(int type, const char *file, int line, const char *fmt, ...) __attribute__ ((format (printf, 4, 5)));
const char *flb_output_name(struct flb_output_instance *ins);
static void sb_destroy_chunk(struct sb_out_chunk *chunk);
void mk_list_del(struct mk_list *entry);
void mk_list_add(struct mk_list *_new, struct mk_list *head);
";

/// r102's verbatim `mem_buf_limit` bodies, with FB-MBL-PINNED-BODIES'
/// prelude cut to what `set_limits` and `protect` name.
const MBL_BODIES: &str = include_str!("../fixtures/fb_046accf6/mem_buf_limit_bodies.c");
const MBL_PRELUDE: &str = "\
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

const MBL_RECORDS: &str = r#"["flb_input_instance", "flb_storage_input", "flb_config", "flb_input_chunk", "cio_ctx", "flb_input_plugin"]"#;

/// The declarations these tests read, in the profile file's shape.
fn declarations() -> LedgerDeclarations {
    parse_declarations(&format!(
        r#"{{
  "schema": "quirin-ledger-declarations/1",
  "ledgers": [
    {{"name": "fs_chunks_size", "field": "fs_chunks_size", "ledger_type": "{SIZE_T}", "maximum": "{SIZE_MAX}"}},
    {{"name": "fs_backlog_chunks_size", "field": "fs_backlog_chunks_size", "ledger_type": "{SIZE_T}",
      "maximum": "{SIZE_MAX}", "pairing": {{"link": "mk_list_add", "unlink": "mk_list_del"}}}}
  ],
  "sites": [
    {{"library": "fluent_bit", "file": "src/flb_input_chunk.c", "function": "flb_input_chunk_output_size_subtract",
      "reading": "transitions", "ledger": "fs_chunks_size", "records": ["flb_output_instance"],
      "sizeof_types": ["int", "unsigned long"], "getter_bodies": ["src/flb_output.c"],
      "signature": {{"result": "void", "parameters": ["struct flb_output_instance *", "{SIZE_T}"],
                     "calls": ["flb_log_check", "flb_log_print", "flb_output_name"]}}}},
    {{"library": "fluent_bit", "file": "plugins/in_storage_backlog/sb.c", "function": "sb_remove_chunk_from_segregated_backlog",
      "reading": "list_iteration", "ledger": "fs_backlog_chunks_size",
      "records": ["flb_output_instance", "sb_out_queue", "sb_out_chunk", "mk_list"],
      "sizeof_types": ["int", "unsigned long"], "getter_bodies": ["src/flb_output.c"]}},
    {{"library": "fluent_bit", "file": "src/flb_input_chunk.c", "function": "flb_input_chunk_protect",
      "reading": "mem_buf_protect", "records": {MBL_RECORDS},
      "sizeof_types": ["int", "unsigned long"], "getter_bodies": ["src/flb_input.c"],
      "signature": {{"result": "int", "parameters": ["struct flb_input_instance *", "{SIZE_T}"], "calls": {MBL_CALLS}}}}},
    {{"library": "fluent_bit", "file": "src/flb_input_chunk.c", "function": "flb_input_chunk_set_limits",
      "reading": "mem_buf_resume", "records": {MBL_RECORDS},
      "sizeof_types": ["int", "unsigned long"], "getter_bodies": ["src/flb_input.c"], "path_budget": 525,
      "signature": {{"result": "{SIZE_T}", "parameters": ["struct flb_input_instance *"], "calls": {MBL_CALLS}}}}}
  ]
}}"#
    ))
    .unwrap()
}

fn site<'a>(declarations: &'a LedgerDeclarations, function: &str) -> &'a DeclaredSite {
    declarations
        .sites
        .iter()
        .find(|site| site.function == function)
        .unwrap()
}

fn unit(source: &str) -> C11TranslationUnit<'_> {
    C11TranslationUnit {
        source,
        ..Default::default()
    }
}

/// Card MEMORY-MODEL-COMPAT-LAYER, applied at integrate/r112: the pinned
/// Fluent Bit `046accf6` text is analysed under its recorded target
/// (`tests/fixtures/fb_046accf6/TARGET`) on every host, as
/// `ledger_transition`'s pinned readers are; under the MSVC host target Clang
/// declares an implicit `size_t` of its own and the unit differs.
#[path = "../support/memory_model.rs"]
mod memory_model;

fn under_fb_046accf6_target(mut unit: C11TranslationUnit<'_>) -> C11TranslationUnit<'_> {
    use crate::c_frontend_identity::{CDataModel, CTargetTriple};
    use crate::legacy_c::{CFrontendFlag, CPreprocessorOption};
    let record = memory_model::recorded_target(memory_model::FB_046ACCF6_TARGET)
        .unwrap_or_else(|reason| panic!("{reason}"));
    let triple = CTargetTriple::parse(record).unwrap_or_else(|reason| panic!("{reason}"));
    assert_eq!(triple.data_model(), Some(CDataModel::Lp64), "FB_SIZE_T");
    unit.preprocessor_options
        .push(CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(
            triple,
        )));
    unit
}

/// [`read_with`] over the pinned text, primary and body both under the
/// recorded target.
fn read_pinned(
    declarations: &LedgerDeclarations,
    site: &DeclaredSite,
    source: &str,
    body: &str,
    dialect: CCompilerDialect,
) -> SiteOutcome {
    let primary = under_fb_046accf6_target(C11TranslationUnit {
        source,
        dialect,
        ..Default::default()
    });
    let body = under_fb_046accf6_target(unit(body));
    read_site(declarations, site, &primary, &[&body], "046accf6")
}

fn read_with(
    declarations: &LedgerDeclarations,
    site: &DeclaredSite,
    source: &str,
    body: &str,
    dialect: CCompilerDialect,
) -> SiteOutcome {
    let primary = C11TranslationUnit {
        source,
        dialect,
        ..Default::default()
    };
    let body = unit(body);
    read_site(declarations, site, &primary, &[&body], "046accf6")
}

#[test]
fn the_verdict_mapping_is_safe_only_for_a_certified_reading() {
    // `QCore.LedgerRoute.verdict_vectors`.
    assert_eq!(verdict(&SiteOutcome::Certified(Value::Null)), "Safe");
    assert_eq!(verdict(&SiteOutcome::Refused("any".into())), "Unknown");
}

#[test]
fn a_declaration_is_total_or_rejected() {
    let base = |sites: &str| {
        format!(
            r#"{{"schema":"quirin-ledger-declarations/1",
               "ledgers":[{{"name":"l","field":"f","ledger_type":"unsigned long","maximum":"{SIZE_MAX}"}}],
               "sites":[{sites}]}}"#
        )
    };
    let site = |extra: &str| {
        format!(
            r#"{{"library":"x","file":"a.c","function":"g","records":[],"sizeof_types":[],{extra}}}"#
        )
    };
    assert!(parse_declarations(&base(&site(r#""reading":"transitions","ledger":"l""#))).is_ok());
    for (text, why) in [
        (
            base("").replace("ledger-declarations/1", "ledger-declarations/9"),
            "schema",
        ),
        (
            base(&site(r#""reading":"transitions","ledger":"l","extra":1"#)),
            "unknown field",
        ),
        (
            base(&site(r#""reading":"transitions","ledger":"m""#)),
            "undeclared ledger",
        ),
        (base(&site(r#""reading":"transitions""#)), "names no ledger"),
        (
            base(&site(r#""reading":"mem_buf_protect","ledger":"l""#)),
            "takes no ledger",
        ),
        (
            base(&format!(
                "{},{}",
                site(r#""reading":"transitions","ledger":"l""#),
                site(r#""reading":"transitions","ledger":"l""#)
            )),
            "declared twice",
        ),
        (
            base(&site(
                r#""reading":"list_iteration","ledger":"l","path_budget":525"#,
            )),
            "takes no path budget",
        ),
        (
            base(&site(
                r#""reading":"transitions","ledger":"l","path_budget":5000"#,
            )),
            "outside",
        ),
    ] {
        let error = parse_declarations(&text).unwrap_err();
        assert!(error.contains(why), "{why}: {error}");
    }
}

#[test]
fn transitions_certify_the_helper_and_refuse_its_bare_update() {
    if !clang_available() {
        return;
    }
    let declarations = declarations();
    let subtract = site(&declarations, "flb_input_chunk_output_size_subtract");
    let outcome = read_with(
        &declarations,
        subtract,
        HELPERS,
        OUTPUT_NAME,
        CCompilerDialect::default(),
    );
    let SiteOutcome::Certified(reading) = outcome else {
        panic!("not certified: {outcome:?}");
    };
    let transitions = reading["transitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|site| site["transition"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        transitions,
        ["underflow_clamp", "underflow_clamp", "discharge"]
    );
    assert_eq!(reading["paths"], 3);
    // A bare wrapping update: rule 92's exact refusal, Unknown.
    let bare = HELPERS.replace(
        "    if (bytes > o_ins->fs_chunks_size) {",
        "    if (bytes > 7) {",
    );
    assert_ne!(bare, HELPERS);
    let outcome = read_with(
        &declarations,
        subtract,
        &bare,
        OUTPUT_NAME,
        CCompilerDialect::default(),
    );
    assert_eq!(
        outcome,
        SiteOutcome::Refused(
            "rule 92: ledger `fs_chunks_size` write is not an admitted saturating transition"
                .into()
        )
    );
    assert_eq!(verdict(&outcome), "Unknown");
    // Without the getter's body route T keeps its base refusal.
    let primary = unit(HELPERS);
    assert_eq!(
        read_site(&declarations, subtract, &primary, &[], "046accf6"),
        SiteOutcome::Refused(
            "unsequenced call/read operands require an explicit ordering model".into()
        )
    );
}

#[test]
fn the_list_iteration_certifies_the_pinned_discharge() {
    if !clang_available() {
        return;
    }
    let declarations = declarations();
    let remove = site(&declarations, "sb_remove_chunk_from_segregated_backlog");
    let source = format!("{SB_PRELUDE}{SB_REMOVE}");
    let SiteOutcome::Certified(reading) = read_pinned(
        &declarations,
        remove,
        &source,
        OUTPUT_NAME,
        CCompilerDialect::Gnu17,
    ) else {
        panic!("not certified");
    };
    assert_eq!(
        reading["outcomes"],
        serde_json::json!([[], ["underflow_clamp"], ["discharge"]])
    );
    assert_eq!(reading["region_paths"], 7);
    // The `break` removed: the matching path continues with its discharge.
    let unbroken = source.replacen("break;", ";", 1);
    assert_ne!(unbroken, source);
    assert!(matches!(
        read_pinned(
            &declarations,
            remove,
            &unbroken,
            OUTPUT_NAME,
            CCompilerDialect::Gnu17
        ),
        SiteOutcome::Refused(_)
    ));
}

#[test]
fn the_mem_buf_limit_steps_certify_the_verbatim_bodies() {
    if !clang_available() {
        return;
    }
    let declarations = declarations();
    let source = format!("{MBL_PRELUDE}{MBL_BODIES}");
    let protect = site(&declarations, "flb_input_chunk_protect");
    let outcome = read_pinned(
        &declarations,
        protect,
        &source,
        INPUT_NAME,
        CCompilerDialect::default(),
    );
    let SiteOutcome::Certified(reading) = outcome else {
        panic!("protect not certified: {outcome:?}");
    };
    assert_eq!(reading["paths"], 8);
    assert_eq!(
        reading["rows"],
        serde_json::to_value(PROTECT_VECTORS).unwrap()
    );
    let set_limits = site(&declarations, "flb_input_chunk_set_limits");
    let SiteOutcome::Certified(reading) = read_pinned(
        &declarations,
        set_limits,
        &source,
        INPUT_NAME,
        CCompilerDialect::default(),
    ) else {
        panic!("set_limits not certified");
    };
    assert_eq!(reading["paths"], 525);
    let mut expected = RESUME_VECTORS.to_vec();
    expected.sort();
    assert_eq!(reading["rows"], serde_json::to_value(expected).unwrap());
    // Without the budget, route T's 64-path bound refuses.
    let mut unbudgeted = set_limits.clone();
    unbudgeted.path_budget = None;
    assert_eq!(
        read_pinned(
            &declarations,
            &unbudgeted,
            &source,
            INPUT_NAME,
            CCompilerDialect::default()
        ),
        SiteOutcome::Refused("callback path limit exceeded".into())
    );
    // Mutation controls: the pause moved above the memory test, and a
    // snapshot written from another value.
    let early = source.replace(
        "    if (flb_input_chunk_is_mem_overlimit(i) == 1) {",
        "    i->mem_buf_status = 0;\n    if (flb_input_chunk_is_mem_overlimit(i) == 1) {",
    );
    assert_ne!(early, source);
    assert_eq!(
        read_pinned(
            &declarations,
            protect,
            &early,
            INPUT_NAME,
            CCompilerDialect::default()
        ),
        SiteOutcome::Refused(
            "rule 92: the paths do not give QCore.MemBufLimitBound.protect_vectors row for row"
                .into()
        )
    );
    let stale = source.replace(
        "    in->mem_chunks_size = total;",
        "    in->mem_chunks_size = 0;",
    );
    assert_ne!(stale, source);
    assert!(matches!(
        read_pinned(&declarations, set_limits, &stale, INPUT_NAME, CCompilerDialect::default()),
        SiteOutcome::Refused(reason) if reason.contains("mem_chunks_size written as")
    ));
}

#[test]
fn the_step_tables_agree_with_their_model_functions() {
    for (storage, rate, store, over, pauses) in PROTECT_VECTORS {
        assert_eq!(pauses, protect_pauses_mem(storage, rate, store, over));
    }
    for (over, running, active, paused, resumed) in RESUME_VECTORS {
        assert_eq!(resumed, resumes(over, running, active, paused));
    }
}
