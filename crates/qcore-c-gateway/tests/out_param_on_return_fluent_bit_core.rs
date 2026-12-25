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

//! Return-correlated out-parameter writers for Fluent Bit core (`flb_pipe_read_all`,
//! `flb_aws_compression_compress`, `flb_read_file`, `flb_gzip_compress`,
//! `flb_zstd_compress`, `flb_msgpack_expand_map`), read directly from their
//! shipped provider declarations in `providers/quirin-provider-fluent-bit`.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::relational_post::RelationOp;

const FLB_PIPE: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_pipe.qv");
const AWS_COMPRESS: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/aws/flb_aws_compress.qv"
);
const AWS_UTIL: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/aws/flb_aws_util.qv"
);
const FLB_GZIP: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_gzip.qv");
const FLB_ZSTD: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_zstd.qv");
const FLB_PARSER_DECODER: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_parser_decoder.qv"
);
const FLB_PACK: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_pack.qv");
const FLB_UTILS: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_utils.qv");
const FSTORE_STORAGE: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/fstore_storage.qv"
);
const LIBC_STDLIB: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/stdlib.qv");

/// Shipped Fluent Bit core writers: (module text, name, written param indices, op, constant).
const WRITERS: &[(&str, &str, &[usize], RelationOp, i64)] = &[
    (FLB_PIPE, "flb_pipe_read_all", &[1], RelationOp::Ne, -1),
    (
        AWS_COMPRESS,
        "flb_aws_compression_compress",
        &[4],
        RelationOp::Eq,
        0,
    ),
    (AWS_UTIL, "flb_read_file", &[2], RelationOp::Eq, 0),
    (FLB_GZIP, "flb_gzip_compress", &[3], RelationOp::Ne, -1),
    (FLB_ZSTD, "flb_zstd_compress", &[3], RelationOp::Ne, -1),
    (
        FLB_PARSER_DECODER,
        "flb_parser_decoder_do",
        &[4],
        RelationOp::Ne,
        -1,
    ),
    (FLB_PACK, "flb_msgpack_expand_map", &[5], RelationOp::Eq, 0),
    (FLB_PACK, "flb_pack_json", &[3, 4], RelationOp::Ne, -1),
    (
        FLB_PACK,
        "flb_pack_json_recs",
        &[3, 4, 5],
        RelationOp::Ne,
        -1,
    ),
    (
        FLB_UTILS,
        "flb_utils_read_file_offset",
        &[4],
        RelationOp::Ne,
        -1,
    ),
    (
        FSTORE_STORAGE,
        "flb_fstore_file_content_copy",
        &[3],
        RelationOp::Ne,
        -1,
    ),
];

/// LLP64-clean C prototypes (no plain `long`).
const DECLARATIONS: &str = r#"
__PTRDIFF_TYPE__ flb_pipe_read_all(int fd, void *buf, __SIZE_TYPE__ count);
int flb_aws_compression_compress(int compression_type, void *in_data, __SIZE_TYPE__ in_len,
                                 void **out_data, __SIZE_TYPE__ *out_len);
int flb_read_file(const char *path, char **out_buf, __SIZE_TYPE__ *out_size);
int flb_gzip_compress(void *in_data, __SIZE_TYPE__ in_len,
                      void **out_data, __SIZE_TYPE__ *out_len);
int flb_zstd_compress(void *in_data, __SIZE_TYPE__ in_len,
                      void **out_data, __SIZE_TYPE__ *out_len);
int flb_msgpack_expand_map(char *map_data, __SIZE_TYPE__ map_size,
                           void **kv_arr, int kv_arr_len,
                           char **out_buf, __SIZE_TYPE__ *out_size);
int flb_pack_json(const char *js, __SIZE_TYPE__ len, char **buffer, __SIZE_TYPE__ *size,
                  int *root_type, __SIZE_TYPE__ *consumed);
int flb_pack_json_recs(const char *js, __SIZE_TYPE__ len, char **buffer, __SIZE_TYPE__ *size,
                       int *root_type, int *out_records, __SIZE_TYPE__ *consumed);
int flb_utils_read_file_offset(char *path, __INT64_TYPE__ offset_start, __INT64_TYPE__ offset_end,
                               char **out_buf, __SIZE_TYPE__ *out_size);
int flb_fstore_file_content_copy(void *fs, void *fsf, void **out_buf, __SIZE_TYPE__ *out_size);
int flb_parser_decoder_do(void *decoders, const char *in_buf, __SIZE_TYPE__ in_size,
                          char **out_buf, __SIZE_TYPE__ *out_size);
double strtod(const char *nptr, char **endptr);
void sink_ptr(const void *p);
void sink_size(__SIZE_TYPE__ n);
void sink_int(int n);
"#;

fn admitted() -> Vec<(&'static str, &'static str)> {
    vec![
        // `flb_engine_start` (`src/flb_engine.c:1725-1736`): pipe read of a dispatch pointer.
        (
            "flb_pipe_read_all_checked_ne_minus_one",
            "int subject(int fd) { void *dispatch; __PTRDIFF_TYPE__ ret; \
             ret = flb_pipe_read_all(fd, &dispatch, sizeof(void *)); \
             if (ret == -1) { return -1; } \
             sink_ptr(dispatch); return 0; }",
        ),
        // Exact `flb_engine.c:1725-1736` idiom: `int ret` (narrowed from `ssize_t`)
        // with `ret != sizeof(...) || dispatch == NULL`.
        (
            "flb_pipe_read_all_checked_sizeof_or_null",
            "int subject(int fd) { void *dispatch; int ret; \
             ret = flb_pipe_read_all(fd, &dispatch, sizeof(void *)); \
             if (ret != sizeof(void *) || dispatch == (void *)0) { return -1; } \
             sink_ptr(dispatch); return 0; }",
        ),
        // `flb_aws_compression_b64_truncate_compress` (`src/aws/flb_aws_compress.c:171-242`).
        (
            "flb_aws_compression_compress_checked_zero",
            "int subject(int ty, void *in_buf, __SIZE_TYPE__ in_len) { \
             void *out_buf; __SIZE_TYPE__ out_len; \
             if (flb_aws_compression_compress(ty, in_buf, in_len, &out_buf, &out_len) != 0) { \
                 return -1; \
             } \
             sink_ptr(out_buf); sink_size(out_len); return 0; }",
        ),
        (
            "flb_read_file_checked_zero",
            "int subject(const char *path) { char *buf; __SIZE_TYPE__ sz; \
             if (flb_read_file(path, &buf, &sz) != 0) { return -1; } \
             sink_ptr(buf); sink_size(sz); return 0; }",
        ),
        (
            "flb_gzip_compress_checked_zero",
            "int subject(void *in_buf, __SIZE_TYPE__ in_len) { \
             void *out_buf; __SIZE_TYPE__ out_len; \
             if (flb_gzip_compress(in_buf, in_len, &out_buf, &out_len) != 0) { return -1; } \
             sink_ptr(out_buf); sink_size(out_len); return 0; }",
        ),
        (
            "flb_zstd_compress_checked_zero",
            "int subject(void *in_buf, __SIZE_TYPE__ in_len) { \
             void *out_buf; __SIZE_TYPE__ out_len; \
             if (flb_zstd_compress(in_buf, in_len, &out_buf, &out_len) != 0) { return -1; } \
             sink_ptr(out_buf); sink_size(out_len); return 0; }",
        ),
        (
            "flb_msgpack_expand_map_checked_zero",
            "int subject(char *m, __SIZE_TYPE__ mlen, void **kv, int klen) { \
             char *out_buf; __SIZE_TYPE__ out_sz; \
             if (flb_msgpack_expand_map(m, mlen, kv, klen, &out_buf, &out_sz) != 0) { return -1; } \
             sink_ptr(out_buf); sink_size(out_sz); return 0; }",
        ),
        // `filter_ecs/ecs.c:445-460` idiom: `if (ret < 0) return -1;` on `flb_pack_json`.
        (
            "flb_pack_json_checked_lt_zero",
            "int subject(const char *js, __SIZE_TYPE__ len) { \
             char *buf; __SIZE_TYPE__ sz; int root_type; int ret; \
             ret = flb_pack_json(js, len, &buf, &sz, &root_type, (void *)0); \
             if (ret < 0) { return -1; } \
             sink_ptr(buf); sink_size(sz); sink_int(root_type); return 0; }",
        ),
        // `if (ret == -1) return -1;` on `flb_pack_json_recs`.
        (
            "flb_pack_json_recs_checked_eq_minus_one",
            "int subject(const char *js, __SIZE_TYPE__ len) { \
             char *buf; __SIZE_TYPE__ sz; int root_type; int recs; int ret; \
             ret = flb_pack_json_recs(js, len, &buf, &sz, &root_type, &recs, (void *)0); \
             if (ret == -1) { return -1; } \
             sink_ptr(buf); sink_size(sz); sink_int(root_type); sink_int(recs); return 0; }",
        ),
        // `out_s3/s3_store.c:831-858` idiom: `if (ret == -1)` on `flb_fstore_file_content_copy`.
        (
            "flb_fstore_file_content_copy_checked_eq_minus_one",
            "int subject(void *fs, void *fsf) { \
             void *buf; __SIZE_TYPE__ sz; int ret; \
             ret = flb_fstore_file_content_copy(fs, fsf, &buf, &sz); \
             if (ret == -1) { return -1; } \
             sink_ptr(buf); sink_size(sz); return 0; }",
        ),
        // `out_azure_blob/azure_blob.c`: `if (ret == -1)` on `flb_utils_read_file_offset`.
        (
            "flb_utils_read_file_offset_checked_lt_zero",
            "int subject(char *path, __INT64_TYPE__ start, __INT64_TYPE__ end) { \
             char *buf; __SIZE_TYPE__ sz; int ret; \
             ret = flb_utils_read_file_offset(path, start, end, &buf, &sz); \
             if (ret < 0) { return -1; } \
             sink_ptr(buf); sink_size(sz); return 0; }",
        ),
        (
            "flb_parser_decoder_do_checked_eq_zero",
            "int subject(void *dec, const char *in_b, __SIZE_TYPE__ in_s) { \
             char *buf; __SIZE_TYPE__ sz; \
             if (flb_parser_decoder_do(dec, in_b, in_s, &buf, &sz) == 0) { \
                 sink_ptr(buf); sink_size(sz); \
             } \
             return 0; }",
        ),
    ]
}

fn controls() -> Vec<(&'static str, &'static str)> {
    vec![
        // Use on the `-1` error branch must stay Unknown.
        (
            "flb_pipe_read_all_failure_branch",
            "int subject(int fd) { void *dispatch; __PTRDIFF_TYPE__ ret; \
             ret = flb_pipe_read_all(fd, &dispatch, sizeof(void *)); \
             if (ret == -1) { sink_ptr(dispatch); return -1; } \
             return 0; }",
        ),
        // Use on the non-zero error branch must stay Unknown.
        (
            "flb_aws_compression_compress_failure_branch",
            "int subject(int ty, void *in_buf, __SIZE_TYPE__ in_len) { \
             void *out_buf; __SIZE_TYPE__ out_len; \
             if (flb_aws_compression_compress(ty, in_buf, in_len, &out_buf, &out_len) != 0) { \
                 sink_size(out_len); return -1; \
             } \
             return 0; }",
        ),
        // Use on the `!= sizeof(...)` error branch must stay Unknown.
        (
            "flb_pipe_read_all_sizeof_mismatch_branch",
            "int subject(int fd) { void *dispatch; __PTRDIFF_TYPE__ ret; \
             ret = flb_pipe_read_all(fd, &dispatch, sizeof(void *)); \
             if (ret != sizeof(void *)) { sink_ptr(dispatch); return -1; } \
             return 0; }",
        ),
        // Unchecked return value must stay Unknown.
        (
            "flb_read_file_unchecked",
            "int subject(const char *path) { char *buf; __SIZE_TYPE__ sz; \
             flb_read_file(path, &buf, &sz); \
             sink_size(sz); return 0; }",
        ),
        // Use on the `ret < 0` error branch of `flb_pack_json` must stay Unknown.
        (
            "flb_pack_json_failure_branch",
            "int subject(const char *js, __SIZE_TYPE__ len) { \
             char *buf; __SIZE_TYPE__ sz; int root_type; int ret; \
             ret = flb_pack_json(js, len, &buf, &sz, &root_type, (void *)0); \
             if (ret < 0) { sink_size(sz); return -1; } \
             return 0; }",
        ),
        // Use on the `ret == -1` error branch of `flb_fstore_file_content_copy` must stay Unknown.
        (
            "flb_fstore_file_content_copy_failure_branch",
            "int subject(void *fs, void *fsf) { \
             void *buf; __SIZE_TYPE__ sz; int ret; \
             ret = flb_fstore_file_content_copy(fs, fsf, &buf, &sz); \
             if (ret == -1) { sink_size(sz); return -1; } \
             return 0; }",
        ),
    ]
}

fn declaration(module: &str, name: &str) -> String {
    let start = module
        .find(&format!("extern fn {name}("))
        .unwrap_or_else(|| panic!("{name} is declared"));
    let rest = &module[start..];
    let end = rest.find("\n};").expect("declaration is closed") + "\n};".len();
    rest[..end].to_owned()
}

fn fixture() -> String {
    let mut text = String::from("module contract;\n");
    for (module, name, _, _, _) in WRITERS {
        text.push('\n');
        text.push_str(&declaration(module, name));
        text.push('\n');
    }
    text
}

fn contract_sources() -> BTreeMap<String, String> {
    BTreeMap::from([("fluent_bit_core_writers.qv".to_owned(), fixture())])
}

fn without_written_clauses() -> BTreeMap<String, String> {
    let text = fixture()
        .lines()
        .filter(|line| !line.contains("resource_written("))
        .collect::<Vec<_>>()
        .join("\n");
    BTreeMap::from([("fluent_bit_core_writers.qv".to_owned(), text)])
}

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-out-param-fb-core-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn review_with(
    sources: &BTreeMap<String, String>,
    full_source: &str,
) -> (&'static str, Vec<String>) {
    let contracts = load_resource_contract_sources(sources).unwrap();
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source: full_source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "review.c",
        "options",
        &contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let leaf = manifest
        .functions
        .iter()
        .find(|leaf| leaf.function == "subject")
        .expect("subject is reviewed");
    let messages = leaf
        .source_observations
        .iter()
        .map(|row| format!("{:?}: {}", row.kind, row.message))
        .collect::<Vec<_>>();
    (
        if messages.is_empty() {
            "Safe"
        } else {
            "Unknown"
        },
        messages,
    )
}

fn full(source: &str) -> String {
    format!("{DECLARATIONS}\n{source}\n")
}

#[test]
fn shipped_fluent_bit_core_writers_load_with_stated_writes() {
    let contracts = load_resource_contract_sources(&contract_sources()).unwrap();
    for (_, name, parameters, op, constant) in WRITERS {
        let facts = contracts
            .written_on_return(name)
            .unwrap_or_else(|| panic!("{name} declares written facts"));
        let mut declared = facts.iter().map(|fact| fact.parameter).collect::<Vec<_>>();
        declared.sort_unstable();
        assert_eq!(&declared, parameters, "{name}");
        for fact in facts {
            assert_eq!(fact.relation.op, *op, "{name}");
            assert_eq!(fact.relation.constant, *constant, "{name}");
        }
    }
}

#[test]
fn admitted_shapes_are_safe_and_require_written_clauses() {
    if !clang_available() {
        return;
    }
    let shipped = contract_sources();
    let bare = without_written_clauses();
    for (id, source) in admitted() {
        let (row, messages) = review_with(&shipped, &full(source));
        assert_eq!(row, "Safe", "{id}: {messages:?}");
        let (bare_row, bare_messages) = review_with(&bare, &full(source));
        assert_eq!(bare_row, "Unknown", "{id} without written clauses");
        assert!(
            bare_messages
                .iter()
                .any(|m| m.contains("initialization of automatic")),
            "{id}: {bare_messages:?}"
        );
    }
}

#[test]
fn failure_branch_and_unchecked_controls_stay_unknown() {
    if !clang_available() {
        return;
    }
    let shipped = contract_sources();
    for (id, source) in controls() {
        let (row, messages) = review_with(&shipped, &full(source));
        assert_eq!(row, "Unknown", "{id}: {messages:?}");
        assert!(
            messages
                .iter()
                .any(|m| m.contains("initialization of automatic")),
            "{id}: {messages:?}"
        );
    }
}

#[test]
fn libc_strtod_endptr_is_unconditionally_written() {
    if !clang_available() {
        return;
    }
    let mut text = String::from("module contract;\n\n");
    text.push_str(&declaration(LIBC_STDLIB, "strtod"));
    text.push('\n');
    let shipped = BTreeMap::from([("stdlib_strtod.qv".to_owned(), text.clone())]);
    let bare_text = text
        .lines()
        .filter(|line| !line.contains("resource_written("))
        .collect::<Vec<_>>()
        .join("\n");
    let bare = BTreeMap::from([("stdlib_strtod.qv".to_owned(), bare_text)]);

    let src = full(
        "void subject(const char *value) { char *suffix; strtod(value, &suffix); sink_ptr(suffix); }",
    );
    let (row, messages) = review_with(&shipped, &src);
    assert_eq!(row, "Safe", "strtod endptr should be Safe: {messages:?}");
    let (bare_row, _) = review_with(&bare, &src);
    assert_eq!(bare_row, "Unknown");
}

#[test]
fn boolean_flag_guarded_init_proves_true_branch_and_refuses_false_branch() {
    if !clang_available() {
        return;
    }
    let shipped = contract_sources();
    let safe_src = full(
        "void subject(int a, int b) { \
         int drop = 0; int elapsed; const char *reason; \
         if (a) { drop = 1; elapsed = 10; reason = \"connect\"; } \
         else if (b) { drop = 1; elapsed = 20; reason = \"io\"; } \
         if (drop) { sink_int(elapsed); sink_ptr(reason); } }",
    );
    let (row, messages) = review_with(&shipped, &safe_src);
    assert_eq!(row, "Safe", "flag-guarded use should be Safe: {messages:?}");

    let unsafe_src = full(
        "void subject(int a, int b) { \
         int drop = 0; int elapsed; \
         if (a) { drop = 1; elapsed = 10; } \
         if (!drop) { sink_int(elapsed); } }",
    );
    let (bad_row, bad_messages) = review_with(&shipped, &unsafe_src);
    assert_eq!(
        bad_row, "Unknown",
        "use on !drop branch must stay Unknown: {bad_messages:?}"
    );
}

#[test]
fn while_one_break_and_positive_for_guard_prove_initialization() {
    if !clang_available() {
        return;
    }
    let shipped = contract_sources();
    // Shape of `flb_sds_cat_utf8`: `while (1) { offset = ...; if (ok) break; }`
    let while1_src = full(
        "void subject(int ok) { __SIZE_TYPE__ offset; \
         while (1) { offset = 4; if (ok) { break; } } \
         sink_size(offset); }",
    );
    let (w_row, w_msgs) = review_with(&shipped, &while1_src);
    assert_eq!(w_row, "Safe", "while(1) break should be Safe: {w_msgs:?}");

    // Local non-pointer guard `n > 0` followed by `for (i = 0; i < n; i++)`.
    let foreach_src = full(
        "void subject(int n, void *first) { \
         void *ev; int i; \
         if (n > 0) { ev = first; } \
         for (i = 0; i < n; i++) { sink_ptr(ev); } }",
    );
    let (f_row, f_msgs) = review_with(&shipped, &foreach_src);
    assert_eq!(
        f_row, "Safe",
        "local positive guard + for loop should be Safe: {f_msgs:?}"
    );

    // Unmutated `mk_event_foreach` shape (`if (e->n_events > 0)` immediately
    // followed by `for (i = 0; i < e->n_events; i++)`) discharges to Safe
    // (Wave F1), while an intervening call/mutation keeps it Unknown.
    let ptr_foreach_src = full(
        "struct evl { int n_events; void *first; }; \
         void subject(struct evl *e) { \
         void *ev; int i; \
         if (e->n_events > 0) { ev = e->first; } \
         for (i = 0; i < e->n_events; i++) { sink_ptr(ev); } }",
    );
    let (p_row, p_msgs) = review_with(&shipped, &ptr_foreach_src);
    assert_eq!(
        p_row, "Safe",
        "unmutated mk_event_foreach pattern should be Safe: {p_msgs:?}"
    );

    let ptr_foreach_mutated_src = full(
        "struct evl { int n_events; void *first; }; \
         void subject(struct evl *e) { \
         void *ev; int i; \
         if (e->n_events > 0) { ev = e->first; } \
         sink_ptr(e); \
         for (i = 0; i < e->n_events; i++) { sink_ptr(ev); } }",
    );
    let (pm_row, _) = review_with(&shipped, &ptr_foreach_mutated_src);
    assert_eq!(
        pm_row, "Unknown",
        "through-pointer guard with intervening call must stay Unknown"
    );
}

#[test]
fn pointer_guards_end_at_any_memory_write() {
    if !clang_available() {
        return;
    }
    let shipped = contract_sources();
    let row = |parameters: &str, between: &str, second: &str| {
        let source = full(&format!(
            "struct evl {{ int n; void *first; }}; \
             struct evv {{ volatile int n; void *first; }}; \
             void other(void); int ask(void); \
             void subject({parameters}) {{ void *v; if (e->n > 0) {{ v = e->first; }} \
             {between} if ({second}) {{ sink_ptr(v); }} }}"
        ));
        review_with(&shipped, &source)
    };
    let (unchanged, messages) = row("struct evl *e", "", "e->n > 0");
    assert_eq!(unchanged, "Safe", "{messages:?}");
    for (name, parameters, between, second) in [
        ("call_between", "struct evl *e", "other();", "e->n > 0"),
        (
            "store_through_pointer",
            "struct evl *e, int *q",
            "*q = 3;",
            "e->n > 0",
        ),
        (
            "store_to_array",
            "struct evl *e, int *q",
            "q[1] = 3;",
            "e->n > 0",
        ),
        (
            "store_to_other_record",
            "struct evl *e, struct evl *f",
            "f->n = 3;",
            "e->n > 0",
        ),
        (
            "step_of_other_record",
            "struct evl *e, struct evl *f",
            "f->n++;",
            "e->n > 0",
        ),
        (
            "store_in_initializer",
            "struct evl *e, int *q",
            "int z = (*q = 3); sink_int(z);",
            "e->n > 0",
        ),
        (
            "store_in_condition",
            "struct evl *e, int *q",
            "",
            "(*q = 3) && e->n > 0",
        ),
        (
            "call_in_condition",
            "struct evl *e",
            "",
            "ask() && e->n > 0",
        ),
        (
            "pointer_reassigned",
            "struct evl *e, struct evl *f",
            "e = f;",
            "e->n > 0",
        ),
        ("pointer_stepped", "struct evl *e", "e++;", "e->n > 0"),
        (
            "atomic_store",
            "struct evl *e, int *q",
            "__atomic_store_n(q, 3, 5);",
            "e->n > 0",
        ),
        (
            "atomic_add",
            "struct evl *e, int *q",
            "__atomic_fetch_add(q, 3, 5);",
            "e->n > 0",
        ),
        (
            "atomic_exchange",
            "struct evl *e, int *q, int *x",
            "__atomic_exchange_n(q, *x, 5);",
            "e->n > 0",
        ),
        (
            "assembly",
            "struct evl *e",
            "__asm__ volatile(\"\" ::: \"memory\");",
            "e->n > 0",
        ),
        (
            "atomic_in_loop",
            "struct evl *e, int *q, int k",
            "for (; k > 0; k--) { __atomic_store_n(q, 3, 5); }",
            "e->n > 0",
        ),
        ("volatile_field", "struct evv *e", "", "e->n > 0"),
    ] {
        let (verdict, messages) = row(parameters, between, second);
        assert_eq!(verdict, "Unknown", "{name}: {messages:?}");
        assert!(
            messages
                .iter()
                .any(|m| m.contains("initialization of automatic v is unproved")),
            "{name}: {messages:?}"
        );
    }
}

#[test]
fn intra_tu_var_guarded_while_one_and_two_hop_forwarding_prove_safe() {
    if !clang_available() {
        return;
    }
    let shipped = contract_sources();

    // Shape of `net_address_unix_socket_peer_pid_raw` and `flb_hash_msgpack_object_list`:
    // `if (result != -1) { *out = ...; } return result;`
    let var_guarded_src = full(
        "int helper(int cond, __SIZE_TYPE__ *out) { \
         int result = cond ? 0 : -1; \
         if (result != -1) { *out = 42; } \
         return result; } \
         void subject(int cond) { __SIZE_TYPE__ sz; \
         if (helper(cond, &sz) == 0) { sink_size(sz); } }",
    );
    let (v_row, v_msgs) = review_with(&shipped, &var_guarded_src);
    assert_eq!(v_row, "Safe", "var-guarded intra-TU write: {v_msgs:?}");

    // Shape of `chunked_trailer_block_size`: `while (1)` with no break.
    let while1_ret_src = full(
        "int scan(int cond, __SIZE_TYPE__ *out) { \
         while (1) { if (cond) { *out = 7; return 0; } return -1; } } \
         void subject(int cond) { __SIZE_TYPE__ sz; \
         if (scan(cond, &sz) == 0) { sink_size(sz); } }",
    );
    let (w_row, w_msgs) = review_with(&shipped, &while1_ret_src);
    assert_eq!(
        w_row, "Safe",
        "while(1) no-break intra-TU write: {w_msgs:?}"
    );

    // Shape of `parse_optional_datapoint_u64` -> `parse_u64_value` (2-hop).
    let two_hop_src = full(
        "static int leaf(int cond, __SIZE_TYPE__ *out) { \
         if (!cond) { return -1; } *out = 9; return 0; } \
         static int wrapper(int cond, __SIZE_TYPE__ *out) { \
         if (leaf(cond, out) != 0) { return -1; } return 0; } \
         void subject(int cond) { __SIZE_TYPE__ sz; \
         if (wrapper(cond, &sz) == 0) { sink_size(sz); } }",
    );
    let (t_row, t_msgs) = review_with(&shipped, &two_hop_src);
    assert_eq!(t_row, "Safe", "2-hop intra-TU forwarder: {t_msgs:?}");

    // Shape of `flb_mp_validate_metric_chunk`: `int ok = 0; if (fn(...) == ok)`.
    let const_local_src = full(
        "void subject(const char *path) { char *buf; __SIZE_TYPE__ sz; int ok = 0; \
         if (flb_read_file(path, &buf, &sz) == ok) { sink_size(sz); } }",
    );
    let (c_row, c_msgs) = review_with(&shipped, &const_local_src);
    assert_eq!(c_row, "Safe", "const-local == ok edge: {c_msgs:?}");
}

#[test]
fn yoda_condition_const_return_join_and_finite_domain_exclusion_prove_safe() {
    if !clang_available() {
        return;
    }
    let shipped = contract_sources();

    // Yoda condition `0 == result` after `result = 0` must not confuse `result`
    // with the narrowed constant `0` (regression guard for cmetrics/cprofiles/ctraces).
    let yoda_src = full(
        "void subject(const char *path) { char *buf; __SIZE_TYPE__ sz; int result = 0; \
         result = flb_read_file(path, &buf, &sz); \
         if (0 == result) { sink_ptr(buf); sink_size(sz); } }",
    );
    let (y_row, y_msgs) = review_with(&shipped, &yoda_src);
    assert_eq!(y_row, "Safe", "Yoda condition 0 == result: {y_msgs:?}");

    // Shape of `flb_http_request_compress_body`: branches either return constant 0
    // or call a wrapper that returns 1 only when a contracted writer succeeded.
    let compress_join_src = full(
        "static int stub_compress(char **out_buf, __SIZE_TYPE__ *out_sz) { return 0; } \
         static int real_compress(const char *path, char **out_buf, __SIZE_TYPE__ *out_sz) { \
             int ret = flb_read_file(path, out_buf, out_sz); \
             if (ret != 0) { return -1; } \
             return 1; \
         } \
         void subject(int mode, const char *path) { \
             char *buf; __SIZE_TYPE__ sz; int result = 0; \
             if (mode == 1) { result = real_compress(path, &buf, &sz); } \
             else if (mode == 2) { result = stub_compress(&buf, &sz); } \
             if (result == 1) { sink_ptr(buf); sink_size(sz); } \
         }",
    );
    let (cj_row, cj_msgs) = review_with(&shipped, &compress_join_src);
    assert_eq!(
        cj_row, "Safe",
        "const-0 + Eq(1) join should prove Safe: {cj_msgs:?}"
    );

    // Shape of `flb_http_client.c::header_lookup`: finite return set {-2, 0, 1},
    // writes on 0; excluding -2 and 1 leaves singleton {0}.
    let finite_dom_src = full(
        "static int lookup(int cond, __SIZE_TYPE__ *out) { \
             if (cond == 1) { return -2; } \
             if (cond == 2) { return 1; } \
             *out = 5; return 0; \
         } \
         void subject(int cond) { __SIZE_TYPE__ len; \
             int ret = lookup(cond, &len); \
             if (ret == -2) { return; } \
             else if (ret == 1) { return; } \
             sink_size(len); \
         }",
    );
    let (fd_row, fd_msgs) = review_with(&shipped, &finite_dom_src);
    assert_eq!(
        fd_row, "Safe",
        "finite-return-domain exclusion should prove Safe: {fd_msgs:?}"
    );

    // Negative control: if one error value (1) is NOT excluded, must stay Unknown!
    let finite_dom_missing_src = full(
        "static int lookup(int cond, __SIZE_TYPE__ *out) { \
             if (cond == 1) { return -2; } \
             if (cond == 2) { return 1; } \
             *out = 5; return 0; \
         } \
         void subject(int cond) { __SIZE_TYPE__ len; \
             int ret = lookup(cond, &len); \
             if (ret == -2) { return; } \
             sink_size(len); \
         }",
    );
    let (fdm_row, _) = review_with(&shipped, &finite_dom_missing_src);
    assert_eq!(
        fdm_row, "Unknown",
        "incomplete finite-domain exclusion must stay Unknown"
    );
}

/// Every admitted and control case's row and observations, pinned by
/// `locks/out_param_on_return_fluent_bit_core.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let sources = contract_sources();
    let pairs = sources
        .iter()
        .map(|(name, text)| (name.as_str(), text.as_str()))
        .collect::<Vec<_>>();
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&pairs);
    let mut session = verdict_lock::VerdictLockSession::new("out_param_on_return_fluent_bit_core");
    for (kind, cases) in [("admitted", admitted()), ("control", controls())] {
        for (id, source) in cases {
            let text = full(source);
            let (row, messages) = review_with(&sources, &text);
            session.record(
                format!("{kind}_{id}"),
                "subject",
                "fluent_bit_core_writers",
                &contracts_sha,
                &text,
                row,
                messages,
            );
        }
    }
    session.verify_or_emit(include_str!(
        "locks/out_param_on_return_fluent_bit_core.verdicts.lock"
    ));
}
