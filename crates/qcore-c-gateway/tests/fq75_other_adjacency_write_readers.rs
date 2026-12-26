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

//! Card **FQ75-OTHER-ADJACENCY-WRITE-READERS** (gateway rules 13y and 72,
//! rule 10o amended): a write of a formal in a spelling token adjacency does
//! not see.
//!
//! `body_*` cases define a contracted callback invoker's own body and `reg_*`
//! cases a contracted registration's (rule 13y); both read the caller that
//! relies on the clause. `slot_*` cases hand an out slot a member of an object
//! the caller supplied (rule 72). `keep` rows are positive controls, `plain`
//! rows spell the write plainly and `neg` rows in parentheses. `lost` is a
//! founded approval the refusal gives up. The third reader of the card, the
//! loop-owner census, is controlled in `quirin-source-analysis`'s
//! `loop_owner_coro_plugin` suite. The base outcomes are in
//! `docs/reports/fq75-other-adjacency-write-readers/README.md`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

/// `size_t` is spelled `__SIZE_TYPE__` so the contract position reads the same
/// under LLP64 (docs/development/windows-types.md).
const PRELUDE: &str = r#"
#define REBIND(v, x) (v) = (x)
typedef char *cfl_sds_t; typedef struct mpack_reader_s mpack_reader_t;
struct list { void **elems; int cnt; void (*free_cb)(void *); };
struct cmt_opts { cfl_sds_t ns; cfl_sds_t subsystem; };
struct cmt_map { struct cmt_opts *opts; };
void *c_alloc(__SIZE_TYPE__ n); void c_free(void *p);
void c_list_init(struct list *rl, int size, void (*free_cb)(void *));
void c_list_add(struct list *rl, void *elem); void c_list_destroy(struct list *rl);
int cmt_mpack_consume_string_tag(mpack_reader_t *reader, cfl_sds_t *output_buffer);
typedef int (*visit_fn)(void *, int, void *);
extern visit_fn other_visitor; extern void *other_context; extern struct list other_list; extern struct cmt_map other_map;
static int visit(void *reader, int index, void *context) { return index > 3; }
"#;

const CONTRACTS: [(&str, &str); 2] = [
    (
        "callbacks.qv",
        include_str!("fixtures/contracts/callbacks.qv"),
    ),
    (
        "mpack_string_out.qv",
        include_str!(
            "../../../providers/quirin-provider-cmetrics/contracts/cmetrics/mpack_string_out.qv"
        ),
    ),
];

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(
        &CONTRACTS
            .iter()
            .map(|(name, text)| ((*name).to_owned(), text.replace("\r\n", "\n")))
            .collect(),
    )
    .expect("the fixture contracts load")
}

/// The unit of a case: `body_*` cases give `c_each`'s body and `reg_*` cases
/// `c_list_init`'s, read at the caller `subject`; every other case gives
/// `subject` itself.
fn source(name: &str, text: &str) -> String {
    if name.starts_with("body_") {
        format!(
            "{PRELUDE}\nint c_each(void *reader, visit_fn cb, void *context) {{ {text} }}\n\
             int subject(void *reader, void *context) {{ return c_each(reader, visit, context); }}\n"
        )
    } else if name.starts_with("reg_") {
        format!(
            "{PRELUDE}\nvoid c_list_init(struct list *rl, int size, void (*free_cb)(void *)) {{ {text} }}\n\
             void subject(void) {{ struct list l; c_list_init(&l, 0, (void *) 0); \
             c_list_add(&l, \"x\"); c_list_destroy(&l); }}\n"
        )
    } else {
        format!("{PRELUDE}\n{text}\n")
    }
}

fn analyze(name: &str, text: &str) -> (AnalysisStatus, Vec<String>) {
    let source = source(name, text);
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected: {error:?}\n{source}"));
    let summary = match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.unwrap(),
    };
    let result = &summary.functions["subject"];
    let mut keys = result
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    eprintln!("outcome: {name} => {:?} {keys:?}", result.status);
    (result.status, keys)
}

const CASES: &[(&str, &str, AnalysisStatus)] = &[
    (
        "body_keep_01_direct",
        "return cb(reader, 0, context);",
        AnalysisStatus::Safe,
    ),
    (
        "body_keep_02_parenthesised_read",
        "if (!(context)) { return 0; } return cb(reader, 0, context);",
        AnalysisStatus::Safe,
    ),
    (
        "body_plain_01_callback",
        "cb = other_visitor; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_plain_02_actual",
        "context = other_context; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_plain_03_compound",
        "context += 1; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_plain_04_post_step",
        "context++; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_plain_05_pre_step",
        "--context; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_01_callback",
        "(cb) = other_visitor; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_02_actual",
        "(context) = other_context; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_03_macro",
        "REBIND(context, other_context); return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_04_double",
        "((context)) = other_context; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_05_compound",
        "(context) += 1; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_06_post_step",
        "(context)++; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_07_pre_step",
        "--(context); return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_08_address",
        "void **slot = &(context); *slot = other_context; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_09_step_after_condition",
        "if (reader) (context)++; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_10_step_after_else",
        "if (reader) { } else (context)++; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_neg_11_compound_after_condition",
        "if (reader) (context) -= 1; return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_plain_06_step_before_comparison",
        "if (context-- > other_context) { } return cb(reader, 0, context);",
        AnalysisStatus::Unknown,
    ),
    (
        "body_keep_03_member_store_elsewhere",
        "struct list *l = &other_list; (l)->cnt = 0; return cb(reader, 0, context);",
        AnalysisStatus::Safe,
    ),
    (
        "reg_keep_01_store",
        "rl->cnt = size; rl->free_cb = free_cb;",
        AnalysisStatus::Safe,
    ),
    (
        "reg_plain_01_holder",
        "rl = &other_list; rl->free_cb = free_cb;",
        AnalysisStatus::Unknown,
    ),
    (
        "reg_neg_01_holder",
        "(rl) = &other_list; rl->free_cb = free_cb;",
        AnalysisStatus::Unknown,
    ),
    (
        "reg_plain_02_holder_step",
        "rl++; rl->free_cb = free_cb;",
        AnalysisStatus::Unknown,
    ),
    (
        "reg_neg_02_holder_step",
        "(rl)++; rl->free_cb = free_cb;",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_keep_01_formal",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Safe,
    ),
    (
        "slot_keep_02_derived",
        "int subject(mpack_reader_t *reader, void *context) { struct cmt_opts *opts; opts = (struct cmt_opts *) context; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Safe,
    ),
    (
        "slot_plain_01_formal",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { struct cmt_opts local; opts = &local; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_01_formal",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { struct cmt_opts local; (opts) = &local; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_02_macro_global",
        "extern struct cmt_opts *other_opts; int subject(mpack_reader_t *reader, struct cmt_opts *opts) { REBIND(opts, other_opts); return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_plain_02_global",
        "extern struct cmt_opts *other_opts; int subject(mpack_reader_t *reader, struct cmt_opts *opts) { opts = other_opts; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_03_post_step",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { (opts)++; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_plain_03_post_step",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { opts++; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_04_compound",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { (opts) += 1; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_05_derived",
        "int subject(mpack_reader_t *reader, void *context) { struct cmt_opts local; struct cmt_opts *opts; opts = (struct cmt_opts *) context; (opts) = &local; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_06_condition",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { struct cmt_opts local; if (((opts) = &local)) { return cmt_mpack_consume_string_tag(reader, &opts->ns); } return 0; }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_keep_03_read_out",
        "int subject(mpack_reader_t *reader, void *context, struct cmt_map *other) { struct cmt_map *map; struct cmt_opts *opts; map = (struct cmt_map *) context; opts = map->opts;  return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Safe,
    ),
    (
        "slot_plain_04_derived_from_global",
        "int subject(mpack_reader_t *reader, void *context, struct cmt_map *other) { struct cmt_map *map; struct cmt_opts *opts; map = (struct cmt_map *) context; opts = map->opts; opts = other_map.opts; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_07_derived_from_global",
        "int subject(mpack_reader_t *reader, void *context, struct cmt_map *other) { struct cmt_map *map; struct cmt_opts *opts; map = (struct cmt_map *) context; opts = map->opts; (opts) = other_map.opts; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_plain_05_derived_step",
        "int subject(mpack_reader_t *reader, void *context, struct cmt_map *other) { struct cmt_map *map; struct cmt_opts *opts; map = (struct cmt_map *) context; opts = map->opts; opts++; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_10_derived_step",
        "int subject(mpack_reader_t *reader, void *context, struct cmt_map *other) { struct cmt_map *map; struct cmt_opts *opts; map = (struct cmt_map *) context; opts = map->opts; (opts)++; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_keep_04_second_root",
        "int subject(mpack_reader_t *reader, void *context, struct cmt_map *other) { struct cmt_map *map; struct cmt_opts *opts; map = (struct cmt_map *) context; opts = map->opts; opts = other->opts; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Safe,
    ),
    (
        "slot_lost_01_second_root_parenthesised",
        "int subject(mpack_reader_t *reader, void *context, struct cmt_map *other) { struct cmt_map *map; struct cmt_opts *opts; map = (struct cmt_map *) context; opts = map->opts; (opts) = other->opts; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_08_for",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { struct cmt_opts local; for ((opts) = &local; ; ) { return cmt_mpack_consume_string_tag(reader, &opts->ns); } }",
        AnalysisStatus::Unknown,
    ),
    (
        "slot_neg_09_comma",
        "int subject(mpack_reader_t *reader, struct cmt_opts *opts) { struct cmt_opts local; int n = 0; n = 1, (opts) = &local; return cmt_mpack_consume_string_tag(reader, &opts->ns); }",
        AnalysisStatus::Unknown,
    ),
];

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

#[test]
fn every_case_has_its_pinned_status() {
    if !clang_available() {
        return;
    }
    let mut wrong = Vec::new();
    for (name, body, expected) in CASES {
        let (status, diagnostics) = analyze(name, body);
        if status != *expected {
            wrong.push(format!("{name}: {status:?} {diagnostics:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&CONTRACTS);
    let mut session = verdict_lock::VerdictLockSession::new("fq75_other_adjacency_write_readers");
    for (name, body, _) in CASES {
        let (status, diagnostics) = analyze(name, body);
        session.record(
            *name,
            "subject",
            "callbacks+mpack_string_out",
            &contracts_sha,
            &source(name, body),
            format!("{status:?}"),
            diagnostics,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!(
        "locks/fq75_other_adjacency_write_readers.verdicts.lock"
    ));
}
