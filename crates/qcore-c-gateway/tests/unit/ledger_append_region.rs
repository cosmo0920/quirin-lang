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

use super::log_order::{BODIES, INPUT_NAME, PRELUDE, first, unit};
use super::*;
use crate::typed_source::budget::{MAX_CONSUMER_PATHS, PathBudget};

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
    let input_name = unit(INPUT_NAME);
    first(
        import_ledger_functions_budgeted(
            &unit(&source),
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
