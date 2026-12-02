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

//! Card FB-MBL-APPEND-REGION-IMPORT (gateway rules 11l, 92): route T over
//! Fluent Bit `046accf6`'s pinned `input_chunk_append_raw`, whole and
//! verbatim (`tests/fixtures/fb_046accf6/mem_buf_limit_bodies.c`, the
//! pinned build's preprocessed text).
//!
//! The first test is the probe: route T's refusals at base (r102's
//! per-import budget at its largest, 1,024), each pinned in order by
//! editing the body one cause at a time.

use super::log_order::{BODIES, INPUT_NAME, PRELUDE, first, pinned_unit};
use super::*;
use crate::typed_source::budget::{MAX_CONSUMER_PATHS, PathBudget};
use std::collections::{BTreeMap, BTreeSet};

/// Every unit of this module is `046accf6` text read under its recorded
/// target (`pinned_unit`, card MEMORY-MODEL-COMPAT-LAYER), so `size_t` is
/// LP64's on every host, never the host's (LLP64 on Windows).
const SIZE_T: &str = FB_SIZE_T;

const APPEND: &str = "input_chunk_append_raw";

/// Every callee the append names.
const APPEND_CALLS: &[&str] = &[
    "flb_input_chunk_is_mem_overlimit",
    "flb_log_check",
    "flb_log_print",
    "flb_input_name",
    "flb_log_check_level",
    "flb_log_suppress_check",
    "memrb_input_chunk_release_space",
    "cfl_time_now",
    "cmt_counter_add",
    "flb_input_paused",
    "memchr",
    "strnlen",
    "strlen",
    "input_chunk_get",
    "flb_input_chunk_get_size",
    "flb_input_chunk_is_up",
    "cio_chunk_up_force",
    "flb_input_chunk_get_real_size",
    "flb_mp_count_log_records",
    "flb_chunk_trace_do_input",
    "update_logs_tag_records_metrics",
    "flb_input_rate_update",
    "flb_metrics_sum",
    "flb_filter_do",
    "flb_input_chunk_write",
    "flb_free",
    "cio_chunk_tx_rollback",
    "cio_chunk_down",
    "cio_chunk_get_content_size",
    "cio_chunk_lock",
    "flb_input_chunk_destroy",
    "cio_chunk_get_content",
    "flb_sp_do",
    "cio_chunk_is_up",
    "flb_input_chunk_update_output_instances",
    "flb_chunk_trace_pre_output",
    "flb_input_chunk_set_limits",
    "flb_input_chunk_protect",
];

const RECORDS: &[&str] = &[
    "flb_input_instance",
    "flb_storage_input",
    "flb_config",
    "flb_input_chunk",
    "cio_ctx",
    "flb_input_plugin",
];

const APPEND_TYPES: [&str; 7] = [
    "struct flb_input_instance *",
    "int",
    SIZE_T,
    "const char *",
    SIZE_T,
    "const void *",
    SIZE_T,
];

const APPEND_SIGNATURE: [(&str, &str, &[&str]); 1] = [(APPEND, "int", &APPEND_TYPES)];

const PROFILE: SourceImportProfile<'static> = SourceImportProfile {
    records: RECORDS,
    sizeof_types: T_SIZEOF,
    signature_constraints: &APPEND_SIGNATURE,
    restricted_calls: APPEND_CALLS,
};

/// The append through rule 92's ordered import at the largest per-import
/// path budget (r102), from `bodies` (the pinned text or a mutant).
fn import_at_base(bodies: &str) -> Result<SourceSummary, String> {
    let source = format!("{PRELUDE}{bodies}");
    let input_name = pinned_unit(INPUT_NAME);
    first(
        import_ledger_functions_budgeted(
            &pinned_unit(&source),
            "046accf6",
            &[APPEND],
            &PROFILE,
            &[&input_name],
            PathBudget::new(MAX_CONSUMER_PATHS).unwrap(),
        )
        .expect("unit admitted"),
    )
}

/// `text` with `old` replaced by `new` (which must occur).
fn edit(text: &str, old: &str, new: &str) -> String {
    assert!(text.contains(old), "{old}");
    text.replace(old, new)
}

/// The probe's edits, one cause each, in the order route T meets them; the
/// refusal pinned after each is the next one.
const PROBE_EDITS: [(&str, &[(&str, &str)]); 4] = [
    (
        // (1) the four `cmt_counter_add` calls, each with a `double` argument
        // (`IntegralToFloating`) and a `(char *[]) {..}` label array.
        "typed-source node `literal character` is not classified by the rule 92 ledger consumer",
        &[
            (
                "                cmt_counter_add(in->cmt_memrb_dropped_chunks, ts,\n                                dropped_chunks, 1, (char *[]) {name});\n                cmt_counter_add(in->cmt_memrb_dropped_bytes, ts,\n                                dropped_bytes, 1, (char *[]) {name});\n",
                "",
            ),
            (
                "        cmt_counter_add(in->cmt_records, ts, ic->added_records,\n                        1, (char *[]) {(char *) flb_input_name(in)});\n",
                "",
            ),
            (
                "        cmt_counter_add(in->cmt_bytes, ts, buf_size,\n                        1, (char *[]) {(char *) flb_input_name(in)});\n",
                "",
            ),
        ],
    ),
    (
        // (2) `memchr(tag, '\0', tag_len)`'s character literal.
        "unmodeled callback expression ImplicitCastExpr",
        &[("memchr(tag, '\\0', tag_len)", "memchr(tag, 0, tag_len)")],
    ),
    (
        // (3) the filesystem branch's `min = (2048000 * 0.01)`.
        "typed-source node `binary >=` is not classified by the rule 92 ledger consumer",
        &[("min = (2048000 * 0.01);", "min = 20480;")],
    ),
    (
        // (4) `real_size >= 0`.
        "uninitialized, escaped, or out-of-scope local read",
        &[("real_size >= 0", "real_size > -1")],
    ),
];

/// The probe's last edit: no local's address escapes (`dropped_*`,
/// `set_down`, `filtered_data_*`, `c_data`/`c_size`), and the two that are
/// then read uninitialised are initialised.
const NO_OUT_PARAMETERS: &[(&str, &str)] = &[
    ("&dropped_chunks, &dropped_bytes", "0, 0"),
    ("&set_down);", "0);"),
    ("&filtered_data_buffer,", "0,"),
    ("&filtered_data_size,", "0,"),
    (
        "    size_t filtered_data_size;\n",
        "    size_t filtered_data_size = 0;\n",
    ),
    ("&c_data, &c_size", "0, 0"),
    (
        "        char *c_data;\n        size_t c_size;\n",
        "        char *c_data = 0;\n        size_t c_size = 0;\n",
    ),
];

#[test]
fn probe_route_t_refuses_the_whole_append_at_base_in_order() {
    if !clang_available() {
        return;
    }
    // Verbatim: `cmt_counter_add`'s `double` argument, before any path.
    let mut bodies = BODIES.to_string();
    assert_eq!(
        import_at_base(&bodies).err().as_deref(),
        Some("unmodeled callback expression ImplicitCastExpr")
    );
    for (refusal, edits) in PROBE_EDITS {
        for (old, new) in edits {
            bodies = edit(&bodies, old, new);
        }
        assert_eq!(import_at_base(&bodies).err().as_deref(), Some(refusal));
    }
    // (5) The out-parameter reads (here `dropped_*`'s, the first executed).
    // With none escaping, the path bound: more than 1,024 explicit paths.
    for (old, new) in NO_OUT_PARAMETERS {
        bodies = edit(&bodies, old, new);
    }
    assert_eq!(
        import_at_base(&bodies).err().as_deref(),
        Some("callback path limit exceeded")
    );
    // `flb_plg_debug`'s expansion and the log arguments no longer refuse
    // (r96's ordering reading): every step above keeps them verbatim.
    assert!(bodies.contains("in->p->name, flb_input_name(in));"));
    assert!(bodies.contains("real_diff, n_records, flb_input_name(in));"));
}

// ---------------------------------------------------------------------------
// The region reading (rules 11l(7), 92).
// ---------------------------------------------------------------------------

use super::mem_buf_limit::{
    Event, Finish, Gate, Memrb, PREMISE_CALLS, WriteExit, calls, events, gate_c, guard,
};
use crate::legacy_c::CCompilerDialect;
use crate::typed_source::SourcePath;
use crate::typed_source::control::ControlAdmission;
use crate::typed_source::region::{RegionResult, RegionSummary, SpanPath, explicit_under_reading};

/// `flb_filter_do` (`src/flb_filter.c:121-326`) as the pinned production
/// build preprocesses it, checked byte for byte by
/// `docs/reports/fb-mbl-append-region-import/scripts/pinned_text.py`.
const FILTER_DO: &str = include_str!("../fixtures/fb_046accf6/filter_do_body.c");

/// What `flb_filter_do`'s body names, cut to the fields it reads, in its own
/// GNU C17 unit as the pinned build reads it (`mk_list_entry` expands to
/// `typeof` and a statement expression).
const FILTER_PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef unsigned long long uint64_t;
struct cmt_counter;
struct flb_metrics;
struct flb_chunk_trace;
struct cio_chunk;
struct flb_input_instance;
struct mk_list { struct mk_list *prev; struct mk_list *next; };
struct flb_time { __PTRDIFF_TYPE__ tm_sec; __PTRDIFF_TYPE__ tm_nsec; };
struct flb_config { struct mk_list filters; };
struct flb_input_chunk {
    int event_type; int total_records; int added_records; __PTRDIFF_TYPE__ stream_off;
    struct flb_chunk_trace *trace; struct cio_chunk *chunk; struct flb_input_instance *in;
};
struct flb_filter_instance;
struct flb_filter_plugin {
    int (*cb_filter) (const void *, size_t, const char *, int, void **, size_t *,
                      struct flb_filter_instance *, struct flb_input_instance *, void *,
                      struct flb_config *);
};
struct flb_filter_instance {
    struct mk_list properties; char *match; void *match_regex; struct flb_filter_plugin *p;
    void *context; struct cmt_counter *cmt_records; struct cmt_counter *cmt_bytes;
    struct cmt_counter *cmt_drop_records; struct cmt_counter *cmt_drop_bytes;
    struct cmt_counter *cmt_add_records; struct flb_metrics *metrics; struct mk_list _head;
};
void *flb_malloc(const size_t size);
void flb_free(void *ptr);
int *__errno_location(void);
void flb_errno_print(int errnum, const char *file, int line);
int flb_log_check(int l);
void flb_log_print(int type, const char *file, int line, const char *fmt, ...);
void *memcpy(void *dest, const void *src, size_t n);
uint64_t cfl_time_now();
int is_active(struct mk_list *in_properties);
int flb_router_match(const char *tag, int tag_len, const char *match, void *match_regex);
int flb_time_get(struct flb_time *tm);
const char *flb_filter_name(struct flb_filter_instance *ins);
int cmt_counter_add(struct cmt_counter *counter, uint64_t timestamp, double val,
                    int labels_count, char **label_vals);
int flb_metrics_sum(int id, size_t val, struct flb_metrics *metrics);
int flb_mp_count_log_records(const void *data, size_t bytes);
int flb_chunk_trace_filter(struct flb_chunk_trace *tracer, void *pfilter, struct flb_time *tm_start,
                           struct flb_time *tm_end, char *buf, size_t buf_size);
";

/// The unit holding `flb_filter_do`'s pinned body.
fn filter_source() -> String {
    format!("{FILTER_PRELUDE}{FILTER_DO}")
}

/// The body units a region import of the append is given (every one, like
/// the append itself, under the recorded target: `flb_filter_do`'s body is
/// pinned `046accf6` text too):
/// `flb_input_name` (r96) and, if asked, `flb_filter_do`.
fn body_units(filter: &str, with_filter: bool) -> Vec<C11TranslationUnit<'_>> {
    let mut units = vec![pinned_unit(INPUT_NAME)];
    if with_filter {
        units.push(under_fb_046accf6_target(C11TranslationUnit {
            source: filter,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        }));
    }
    units
}

/// `function` of `bodies` through rule 92's region import.
fn import_region_budget(
    bodies: &str,
    function: &str,
    with_filter: bool,
    paths: usize,
) -> Result<RegionSummary, String> {
    let source = format!("{PRELUDE}{bodies}");
    let filter = filter_source();
    let units = body_units(&filter, with_filter);
    let refs = units.iter().collect::<Vec<_>>();
    let profile = profile_for(function);
    match import_ledger_regions(
        &pinned_unit(&source),
        "046accf6",
        &[function],
        &profile,
        &refs,
        PathBudget::new(paths).unwrap(),
    )
    .expect("unit admitted")
    .into_iter()
    .next()
    {
        Some(RegionResult::Summary(summary)) => Ok(summary),
        Some(RegionResult::Unknown { reason, .. }) => Err(reason),
        None => panic!("no result"),
    }
}

fn import_region(bodies: &str, with_filter: bool) -> Result<RegionSummary, String> {
    import_region_budget(bodies, APPEND, with_filter, MAX_CONSUMER_PATHS)
}

const SET_LIMITS_TYPES: [&str; 1] = ["struct flb_input_instance *"];
const PROTECT_TYPES: [&str; 2] = ["struct flb_input_instance *", SIZE_T];
const PINNED_SIGNATURES: [(&str, &str, &[&str]); 3] = [
    (APPEND, "int", &APPEND_TYPES),
    ("flb_input_chunk_set_limits", SIZE_T, &SET_LIMITS_TYPES),
    ("flb_input_chunk_protect", "int", &PROTECT_TYPES),
];

fn profile_for(function: &str) -> SourceImportProfile<'static> {
    let at = PINNED_SIGNATURES
        .iter()
        .position(|(name, _, _)| *name == function)
        .expect("a pinned body");
    SourceImportProfile {
        records: RECORDS,
        sizeof_types: T_SIZEOF,
        signature_constraints: &PINNED_SIGNATURES[at..=at],
        restricted_calls: APPEND_CALLS_AND_LIMITS,
    }
}

/// The callees of the three pinned bodies.
const APPEND_CALLS_AND_LIMITS: &[&str] = &[
    "flb_input_chunk_is_mem_overlimit",
    "flb_log_check",
    "flb_log_print",
    "flb_input_name",
    "flb_log_check_level",
    "flb_log_suppress_check",
    "memrb_input_chunk_release_space",
    "cfl_time_now",
    "cmt_counter_add",
    "flb_input_paused",
    "memchr",
    "strnlen",
    "strlen",
    "input_chunk_get",
    "flb_input_chunk_get_size",
    "flb_input_chunk_is_up",
    "cio_chunk_up_force",
    "flb_input_chunk_get_real_size",
    "flb_mp_count_log_records",
    "flb_chunk_trace_do_input",
    "update_logs_tag_records_metrics",
    "flb_input_rate_update",
    "flb_metrics_sum",
    "flb_filter_do",
    "flb_input_chunk_write",
    "flb_free",
    "cio_chunk_tx_rollback",
    "cio_chunk_down",
    "cio_chunk_get_content_size",
    "cio_chunk_lock",
    "flb_input_chunk_destroy",
    "cio_chunk_get_content",
    "flb_sp_do",
    "cio_chunk_is_up",
    "flb_input_chunk_update_output_instances",
    "flb_chunk_trace_pre_output",
    "flb_input_chunk_set_limits",
    "flb_input_chunk_protect",
    "flb_input_chunk_total_size",
    "flb_input_chunk_is_storage_overlimit",
    "flb_input_rate_gate_maybe_resume",
    "flb_input_rate_gate_protect",
    "flb_input_resume",
    "flb_input_pause",
];

/// Route T's explicit enumeration of `function` under the region reading.
fn explicit(bodies: &str, function: &str, with_filter: bool) -> Result<Vec<SourcePath>, String> {
    let source = format!("{PRELUDE}{bodies}");
    let filter = filter_source();
    let units = body_units(&filter, with_filter);
    let refs = units.iter().collect::<Vec<_>>();
    explicit_under_reading(
        &pinned_unit(&source),
        &[function],
        &profile_for(function),
        &LEDGER_REGION_ADMISSION,
        &ControlAdmission::LEGACY,
        &refs,
        PathBudget::new(MAX_CONSUMER_PATHS).unwrap(),
    )
    .expect("unit admitted")
    .remove(0)
}

/// The append cut after its entry and tag clean-up, before `input_chunk_get`
/// (`return 0` closes it): small enough to enumerate explicitly, with the
/// lifts it needs (the metric calls, `'\0'`, the out-parameter reads).
fn append_entry_prefix() -> String {
    let cut = BODIES
        .find("    ic = input_chunk_get(in, event_type, tag, tag_len, buf_size, &set_down);")
        .unwrap();
    format!("{}    return 0;\n}}\n", &BODIES[..cut])
}

#[test]
fn region_expansion_is_the_explicit_enumeration() {
    if !clang_available() {
        return;
    }
    // `set_limits` (525 paths; r102's budgeted import gives the same list),
    // `protect` (8), and the append's entry prefix with its lifts: every
    // chain expanded is route T's explicit path list, in its order, byte for
    // byte (`QCore.TypedSourceRegion.region_exact`).
    for (bodies, function, count) in [
        (BODIES.to_string(), "flb_input_chunk_set_limits", 525),
        (BODIES.to_string(), "flb_input_chunk_protect", 8),
        (append_entry_prefix(), APPEND, 463),
    ] {
        let region = import_region_budget(&bodies, function, true, MAX_CONSUMER_PATHS).unwrap();
        let listed = explicit(&bodies, function, true).unwrap();
        assert_eq!(listed.len(), count, "{function}");
        assert_eq!(region.path_count(), count as u128, "{function}");
        assert_eq!(
            region.expand(MAX_CONSUMER_PATHS).unwrap(),
            listed,
            "{function}"
        );
        assert_eq!(
            region.longest_path(),
            listed
                .iter()
                .map(|path| path.operations.len())
                .max()
                .unwrap()
        );
    }
}

/// `for_each_span` (APPEND-REGION-MEMORY) visits exactly the chains the old
/// vector-building walk returns, in its order, byte for byte, on every span
/// of `set_limits` (525 paths), `protect` (8) and the append's entry prefix
/// (463); and its limit refuses at the same count with the same text.
#[test]
fn the_span_visitor_is_the_vector_walk() {
    if !clang_available() {
        return;
    }
    const EXCEEDED: &str = "region span limit exceeded";
    for (bodies, function, count) in [
        (BODIES.to_string(), "flb_input_chunk_set_limits", 525),
        (BODIES.to_string(), "flb_input_chunk_protect", 8),
        (append_entry_prefix(), APPEND, 463),
    ] {
        let region = import_region_budget(&bodies, function, true, MAX_CONSUMER_PATHS).unwrap();
        let cuts = region.segment_count();
        // A span starts at a cut that has nodes (`0..cuts`) and ends at
        // any later cut or at the function's end (`cuts`).
        for from in 0..cuts {
            for to in from..=cuts {
                let listed = region.span_by_vector(from, to, SPAN_LIMIT).unwrap();
                let mut visited = Vec::new();
                region
                    .for_each_span(from, to, SPAN_LIMIT, |span| {
                        visited.push(span.clone());
                        Ok(())
                    })
                    .unwrap();
                assert_eq!(visited, listed, "{function} [{from}, {to})");
                assert_eq!(region.span(from, to, SPAN_LIMIT), Ok(listed.clone()));
                if from == 0 && to == cuts {
                    assert_eq!(listed.len(), count, "{function}");
                }
                // At limit - 1 both refuse (the visitor having seen exactly
                // limit - 1 chains); at the limit both give every chain.
                let n = listed.len();
                for limit in [n.saturating_sub(1), n] {
                    let mut seen = 0usize;
                    let streamed = region.for_each_span(from, to, limit, |_| {
                        seen += 1;
                        Ok(())
                    });
                    let vector = region.span_by_vector(from, to, limit);
                    if limit < n {
                        assert_eq!(streamed, Err(EXCEEDED.to_string()));
                        assert_eq!(vector.err().as_deref(), Some(EXCEEDED));
                        assert_eq!(seen, limit, "{function} [{from}, {to})");
                    } else {
                        assert_eq!(streamed, Ok(()));
                        assert_eq!(vector.map(|v| v.len()), Ok(n));
                        assert_eq!(seen, n);
                    }
                }
            }
        }
        // A visitor's error stops the walk at once and is the result.
        let mut seen = 0usize;
        let stopped = region.for_each_span(0, cuts, SPAN_LIMIT, |_| {
            seen += 1;
            Err("stop".into())
        });
        assert_eq!((stopped, seen), (Err("stop".to_string()), 1));
    }
}

/// The pinned append with `c_data`/`c_size` initialised: the one edit that
/// stands for the decision this card hands back (they are read after
/// `cio_chunk_get_content`, whose body writes them only on success).
fn append_defined() -> String {
    edit(
        BODIES,
        "        char *c_data;\n        size_t c_size;\n",
        "        char *c_data = 0;\n        size_t c_size = 0;\n",
    )
}

#[test]
fn the_verbatim_append_stops_only_at_its_indeterminate_out_parameters() {
    if !clang_available() {
        return;
    }
    const UNDEFINED: &str = "uninitialized, escaped, or out-of-scope local read";
    // Every earlier refusal is lifted; what stays is the memory read of
    // `c_data` after `cio_chunk_get_content`, which writes `*buf` and `*size`
    // only on its success returns (`cio_chunk.c:244-272`), and whose result
    // the append ignores.
    assert_eq!(
        import_region(BODIES, true).err().as_deref(),
        Some(UNDEFINED)
    );
    // `filtered_data_size` is defined only by `flb_filter_do`'s body, which
    // writes `*out_data` and `*out_bytes` before any statement can return:
    // without the body the read refuses.
    assert_eq!(
        import_region(&append_defined(), false).err().as_deref(),
        Some(UNDEFINED)
    );
    let filter = filter_source();
    let filter_unit = under_fb_046accf6_target(C11TranslationUnit {
        source: &filter,
        dialect: CCompilerDialect::Gnu17,
        ..Default::default()
    });
    let text = crate::legacy_c::validate_unrestricted_c11(&filter_unit).unwrap();
    let definition =
        crate::typed_c_ast::function_ast(&text, &filter_unit, "flb_filter_do").unwrap();
    assert_eq!(
        crate::typed_source::region::written_out_parameters(&definition),
        Ok([3, 4].into_iter().collect())
    );
    // The writer proof stops at the first statement that can return or
    // call: a write after it proves nothing.
    let late = edit(
        &filter,
        "    *out_data = ((void*)0);\n    *out_bytes = 0;\n    ntag = flb_malloc(tag_len + 1);\n",
        "    ntag = flb_malloc(tag_len + 1);\n    *out_data = ((void*)0);\n    *out_bytes = 0;\n",
    );
    let late_unit = under_fb_046accf6_target(C11TranslationUnit {
        source: &late,
        dialect: CCompilerDialect::Gnu17,
        ..Default::default()
    });
    let text = crate::legacy_c::validate_unrestricted_c11(&late_unit).unwrap();
    let definition = crate::typed_c_ast::function_ast(&text, &late_unit, "flb_filter_do").unwrap();
    assert_eq!(
        crate::typed_source::region::written_out_parameters(&definition),
        Ok(Default::default())
    );
}

/// The events of a span chain's own operations (symbols resolved over the
/// whole path, the entry prefix's events dropped).
fn span_events(span: &SpanPath) -> Vec<Event> {
    let before = events(&SourcePath {
        operations: span.path.operations[..span.start].to_vec(),
    })
    .len();
    events(&span.path)[before..].to_vec()
}

const SPAN_LIMIT: usize = 1 << 20;

/// r88's gate rows (`entry_rows`) over the whole append: every chain from the
/// function's entry to `input_chunk_get`, each continuing one with its gate
/// arm and its `memrb` arm; every chain that ends there returns -1.
fn whole_entry_rows(region: &RegionSummary) -> Result<Vec<(Memrb, Gate)>, String> {
    let get = region.first_segment_calling("input_chunk_get").unwrap();
    let mut rows = BTreeSet::new();
    region.for_each_span(0, get, SPAN_LIMIT, |span| {
        let events = span_events(span);
        let released = !calls(&events, "memrb_input_chunk_release_space").is_empty();
        if released
            && (guard(&events, "storage_type", "10") != Some(true)
                || guard(&events, "flb_input_chunk_is_mem_overlimit", "") != Some(true))
        {
            return Err("memrb release outside its arm".into());
        }
        if span.ended {
            if events.last() != Some(&Event::Return("-1".into())) {
                return Err("an entry exit other than -1".into());
            }
            return Ok(());
        }
        let gate = match (
            guard(&events, "flb_input_paused", "1"),
            guard(&events, "is_shutting_down", "0"),
            guard(&events, "flags", "0"),
        ) {
            (Some(false), None, None) => Gate::Running,
            (Some(true), Some(false), Some(false)) => Gate::ShutdownFlush,
            other => return Err(format!("falls through with gate {other:?}")),
        };
        let row = match gate {
            Gate::Running => (false, false, false),
            Gate::ShutdownFlush => (true, true, true),
        };
        assert!(gate_c(row.0, row.1, row.2));
        let memrb = match (guard(&events, "storage_type", "10"), released) {
            (Some(false), false) => Memrb::OtherStore,
            (Some(true), false) => Memrb::BelowLimit,
            (Some(true), true) => Memrb::Released,
            other => return Err(format!("memrb arm {other:?}")),
        };
        rows.insert((memrb, gate));
        Ok(())
    })?;
    Ok(rows.into_iter().collect())
}

/// r88's write rows (`write_rows`) over the whole append: every chain from
/// `input_chunk_get` through the failed write's return, by its exit.
fn whole_write_rows(region: &RegionSummary) -> Result<BTreeMap<WriteExit, usize>, String> {
    let get = region.first_segment_calling("input_chunk_get").unwrap();
    let after = region
        .first_segment_calling("cio_chunk_tx_rollback")
        .unwrap()
        + 1;
    let mut rows = BTreeMap::new();
    region.for_each_span(get, after, SPAN_LIMIT, |span| {
        let events = span_events(span);
        let written = calls(&events, "flb_input_chunk_write");
        let failed = guard(&events, "flb_input_chunk_write", "-1");
        let row = match written.as_slice() {
            [] => WriteExit::Unwritten,
            [at] => {
                let Event::Call(_, arguments) = &events[*at] else {
                    unreachable!()
                };
                match failed {
                    Some(true) => {
                        if calls(&events[*at..], "cio_chunk_tx_rollback").len() != 1 {
                            return Err("failed write without rollback".into());
                        }
                        WriteExit::Failed
                    }
                    // `buf_size`, or the memory read of `filtered_data_size`
                    // (slot 23) that `flb_filter_do` wrote.
                    Some(false) => match arguments[2].as_str() {
                        "param6" => WriteExit::Written("buf_size"),
                        "local23" => WriteExit::Written("filtered"),
                        other => return Err(format!("write of {other}")),
                    },
                    None => return Err("write result untested".into()),
                }
            }
            _ => return Err("more than one write on a path".into()),
        };
        *rows.entry(row).or_default() += 1;
        Ok(())
    })?;
    Ok(rows)
}

/// The calls a whole finish path may make besides its exit's own: r88's
/// premise calls, and the calls r88's segmented fixture dropped as stated
/// deviations (reads, the chunk lock, the filesystem-only down branch's
/// tests, the log calls under P-MBL-NO-REENTRY, the trace).
const WHOLE_PREMISE_CALLS: &[&str] = &[
    "flb_input_chunk_get_size",
    "cio_chunk_lock",
    "cio_chunk_get_content",
    "flb_input_chunk_is_mem_overlimit",
    "cio_chunk_is_up",
    "flb_input_chunk_get_real_size",
    "flb_log_check",
    "flb_log_print",
    "flb_input_name",
    "flb_chunk_trace_pre_output",
];

/// r88's finish rows (`finish_rows`) over the whole append: every chain from
/// the content-size read to the function's end.
fn whole_finish_rows(region: &RegionSummary) -> Result<BTreeMap<Finish, usize>, String> {
    let content = region
        .first_segment_calling("cio_chunk_get_content_size")
        .unwrap();
    let mut rows = BTreeMap::new();
    region.for_each_span(content, region.segment_count(), SPAN_LIMIT, |span| {
        let events = span_events(span);
        let names: Vec<&str> = events
            .iter()
            .filter_map(|e| match e {
                Event::Call(name, _) => Some(name.as_str()),
                _ => None,
            })
            .filter(|name| !PREMISE_CALLS.contains(name) && !WHOLE_PREMISE_CALLS.contains(name))
            .collect();
        let row = match names.as_slice() {
            ["flb_input_chunk_destroy", "flb_input_chunk_set_limits"] => Finish::Emptied,
            ["flb_input_chunk_destroy"] => Finish::Unroutable,
            ["flb_input_chunk_set_limits", "flb_input_chunk_protect"] => {
                if !matches!(events.iter().rev().find(|e| matches!(e, Event::Call(..))), Some(Event::Call(name, _)) if name == "flb_input_chunk_protect")
                {
                    return Err("a call after protect".into());
                }
                Finish::Stored
            }
            other => return Err(format!("unclassified finish {other:?}")),
        };
        *rows.entry(row).or_default() += 1;
        Ok(())
    })?;
    Ok(rows)
}

#[test]
fn the_whole_append_reads_r88_gate_write_and_finish_rows_row_for_row() {
    if !clang_available() {
        return;
    }
    let whole = import_region(&append_defined(), true).unwrap();
    // Every path, none merged: 1,590,868,483 chains over 60 segments, the
    // longest 223 operations (route T's 512 holds), at most 256 nodes at a
    // cut (r102's 1,024 holds).
    assert_eq!(whole.path_count(), 1_590_868_483);
    assert_eq!(whole.longest_path(), 223);
    assert_eq!(whole.segment_count(), 60);
    assert_eq!(whole.widths().into_iter().max(), Some(256));
    // r88's gate vectors: the admitted rows of `gate_vectors`, each with
    // the three `memrb` arms, and every refusal returns -1.
    let mut expected = Vec::new();
    for memrb in [Memrb::OtherStore, Memrb::BelowLimit, Memrb::Released] {
        for gate in [Gate::Running, Gate::ShutdownFlush] {
            expected.push((memrb, gate));
        }
    }
    assert_eq!(whole_entry_rows(&whole), Ok(expected));
    // r88's write rows: one write per path, of `final_data_size` (`buf_size`
    // or the filter's output), a failed one rolled back.
    let written = whole_write_rows(&whole).unwrap();
    assert_eq!(
        written.keys().copied().collect::<Vec<_>>(),
        [
            WriteExit::Unwritten,
            WriteExit::Failed,
            WriteExit::Written("buf_size"),
            WriteExit::Written("filtered"),
        ]
    );
    // r88's finish rows: an emptied chunk refreshes the snapshot, an
    // unroutable one is destroyed, and every stored write reaches
    // `set_limits` and then `protect`, the last call.
    let finished = whole_finish_rows(&whole).unwrap();
    assert_eq!(
        finished.keys().copied().collect::<Vec<_>>(),
        [Finish::Emptied, Finish::Unroutable, Finish::Stored]
    );
    // The span chains each reader saw (from every node at the span's first
    // cut, so they count chains of the span, not whole paths).
    assert_eq!(
        written.values().copied().collect::<Vec<_>>(),
        [69_216, 55_296, 6_912, 6_912]
    );
    assert_eq!(
        finished.values().copied().collect::<Vec<_>>(),
        [256, 1_536, 138_240]
    );
}

#[test]
fn a_mutated_whole_append_reads_other_rows() {
    if !clang_available() {
        return;
    }
    let defined = append_defined();
    // r88's mutation controls, on the whole body: no gate, a second write,
    // protect before the snapshot is refreshed, and a skipped protect.
    let ungated = edit(
        &defined,
        "    if (flb_input_paused(in) == 1 &&\n        (in->config->is_shutting_down == 0 ||\n         (in->flags & 8192) == 0)) {\n        if (flb_log_check(4)) flb_log_print(4, ((void*)0), 0, \"[input chunk] %s is paused, cannot append records\", flb_input_name(in));\n        return -1;\n    }\n",
        "",
    );
    assert!(whole_entry_rows(&import_region(&ungated, true).unwrap()).is_err());
    let twice = edit(
        &defined,
        "    if (ret != 0) {\n        ic->added_records = 0;",
        "    ret = flb_input_chunk_write(ic, final_data_buffer, final_data_size);\n    if (ret != 0) {\n        ic->added_records = 0;",
    );
    assert!(whole_write_rows(&import_region(&twice, true).unwrap()).is_err());
    let early = edit(
        &defined,
        "    flb_input_chunk_set_limits(in);\n    si = (struct flb_storage_input *) in->storage;",
        "    flb_input_chunk_protect(in, final_data_size);\n    flb_input_chunk_set_limits(in);\n    si = (struct flb_storage_input *) in->storage;",
    );
    assert!(whole_finish_rows(&import_region(&early, true).unwrap()).is_err());
    let skipped = edit(
        &defined,
        "    flb_input_chunk_protect(in, final_data_size);\n    return 0;\n}",
        "    return 0;\n}",
    );
    assert!(whole_finish_rows(&import_region(&skipped, true).unwrap()).is_err());
}

#[test]
fn the_node_budget_is_exact() {
    if !clang_available() {
        return;
    }
    // The widest cut holds 256 nodes: a budget of 255 refuses, as any past
    // it is Unknown, and never truncates (`region_exceeded`).
    assert_eq!(
        import_region_budget(&append_defined(), APPEND, true, 255)
            .err()
            .as_deref(),
        Some("region node limit exceeded")
    );
    assert_eq!(
        import_region_budget(&append_defined(), APPEND, true, 256)
            .unwrap()
            .path_count(),
        1_590_868_483
    );
}

/// The figures and the conversion table `QCore.TypedSourceRegion` states.
#[test]
fn the_region_figures_are_the_lean_ones() {
    let lean = include_str!("../../../../proof/QCore/TypedSourceRegion.lean");
    for line in [
        "def appendPaths : Nat := 1590868483",
        "def appendWidest : Nat := 256",
        "def appendLongest : Nat := 223",
        "def maxConsumerPaths : Nat := 1024",
        "def maxOperations : Nat := 512",
    ] {
        assert!(lean.contains(line), "{line}");
    }
    assert_eq!(MAX_CONSUMER_PATHS, 1024);
    for (cast, fault, class) in crate::typed_source::region::CAST_TABLE {
        let class = match class {
            "value-neutral" => ".valueNeutral",
            _ => ".obligationBearing",
        };
        assert!(
            lean.contains(&format!("(\"{cast}\", {fault}, {class})")),
            "{cast}"
        );
    }
}
