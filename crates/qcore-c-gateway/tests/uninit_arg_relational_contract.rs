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

//! Card **UNINIT-ARG-RELATIONAL-CONTRACT-NOT-APPLIED**:
//! Establish, with a fixture of the `ctr_mpack_utils.c:424,438` shape
//! (`for` -> `result = writer(&out)` -> `if (0 == result) { while (...) { use(out); } destroy(out); }`)
//! and the shipped ctraces / cmetrics / cycle19 contract sets, whether the
//! source review's contract set or the must-initialize walk loses the
//! `resource_on_return(eq, 0, resource_out(output_buffer, ...))` class, and
//! verify strict fail-closed negative controls.

#[path = "support/clang_gap.rs"]
mod clang_gap;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use clang_gap::clang_available;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::index_extent::source_observations::ObservationKind;
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_contract::contract_loader::{
    load_resource_contract_manifest, load_resource_contract_sources,
};
use qcore_schemas::contract::ResourceContracts;
use qcore_schemas::contract_refutation::{ContractRefutation, RefutationKind, RefutationTable};
use qcore_schemas::contract_revision::PinMismatchReason;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-uninit-arg-relational-{}-{}",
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

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn load_shipped_ctraces_contracts() -> ResourceContracts {
    let root = repo_root();
    let core_path =
        root.join("providers/quirin-provider-ctraces/contracts/ctraces/resource_mpack_core.qv");
    let out_path =
        root.join("providers/quirin-provider-ctraces/contracts/ctraces/mpack_string_out.qv");
    let sources = BTreeMap::from([
        (
            "ctraces/resource_mpack_core.qv".to_owned(),
            fs::read_to_string(&core_path).unwrap(),
        ),
        (
            "ctraces/mpack_string_out.qv".to_owned(),
            fs::read_to_string(&out_path).unwrap(),
        ),
    ]);
    load_resource_contract_sources(&sources).unwrap()
}

fn load_shipped_cmetrics_contracts() -> ResourceContracts {
    let root = repo_root();
    let out_path =
        root.join("providers/quirin-provider-cmetrics/contracts/cmetrics/mpack_string_out.qv");
    let sources = BTreeMap::from([(
        "cmetrics/mpack_string_out.qv".to_owned(),
        fs::read_to_string(&out_path).unwrap(),
    )]);
    load_resource_contract_sources(&sources).unwrap()
}

fn uninit_observations(source: &str, function: &str, contracts: &ResourceContracts) -> Vec<String> {
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "ctr_mpack_utils_shape.c",
        "options",
        contracts,
    )
    .unwrap();
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let leaf = manifest
        .functions
        .iter()
        .find(|leaf| leaf.function == function)
        .unwrap_or_else(|| panic!("function `{function}` must be reviewed"));
    let messages = leaf
        .source_observations
        .iter()
        .filter(|obs| obs.kind == ObservationKind::UninitializedCallArgument)
        .map(|obs| obs.message.clone())
        .collect::<Vec<_>>();
    // The initialization property alone: an open observation is Unknown.
    verdict_lock::record_running_case(
        &format!("// function: {function}\n{source}"),
        if messages.is_empty() {
            "Safe"
        } else {
            "Unknown"
        },
        messages.clone(),
    );
    messages
}

/// Exact LLP64-safe replica of `ctr_mpack_unpack_map` (`lib/ctraces/src/ctr_mpack_utils.c:390-450`):
/// `for` -> `result = ctr_mpack_consume_string_tag(reader, &key_name)` ->
/// `if (CTR_MPACK_SUCCESS == result) { while (...) { if (0 == strcmp(..., key_name)) { ... } } cfl_sds_destroy(key_name); }`.
const CTR_MPACK_UNPACK_MAP_HEADER: &str = r#"
/* LLP64-clean: no plain long, sizes spelled via __SIZE_TYPE__, no hosted headers. */
typedef char *cfl_sds_t;
typedef struct mpack_reader_t { int dummy; } mpack_reader_t;
typedef int (*ctr_mpack_unpacker_entry_callback_fn_t)(
    mpack_reader_t *reader,
    __SIZE_TYPE__ index,
    void *context);
struct ctr_mpack_map_entry_callback_t {
    const char *identifier;
    ctr_mpack_unpacker_entry_callback_fn_t handler;
};
#define CTR_MPACK_SUCCESS 0
#define CTR_MPACK_CORRUPT_INPUT_DATA_ERROR 3
#define CTR_MPACK_UNEXPECTED_KEY_ERROR 9
#define CTR_MPACK_MAX_MAP_ENTRY_COUNT 10
int strcmp(const char *a, const char *b);
void cfl_sds_destroy(cfl_sds_t s);
void *memset(void *dst, int c, __SIZE_TYPE__ n);
int other_status(void);
"#;

const CTR_MPACK_CONSUME_STRING_TAG_DECL: &str = r#"
int ctr_mpack_consume_string_tag(mpack_reader_t *reader, cfl_sds_t *output_buffer);
"#;

const CTR_MPACK_CONSUME_STRING_TAG_DEF: &str = r#"
cfl_sds_t cfl_sds_create_size(__SIZE_TYPE__ size);
int mpack_reader_ok(mpack_reader_t *reader);
int ctr_mpack_consume_string_tag(mpack_reader_t *reader, cfl_sds_t *output_buffer)
{
    if (output_buffer == (void *)0 || reader == (void *)0) {
        return 1;
    }
    if (!mpack_reader_ok(reader)) {
        return 2;
    }
    *output_buffer = cfl_sds_create_size(16);
    if (*output_buffer == (void *)0) {
        return 4;
    }
    return CTR_MPACK_SUCCESS;
}
"#;

const CTR_MPACK_UNPACK_MAP_BODY: &str = r#"
int ctr_mpack_unpack_map(mpack_reader_t *reader,
                         struct ctr_mpack_map_entry_callback_t *callback_list,
                         void *context,
                         unsigned int entry_count)
{
    struct ctr_mpack_map_entry_callback_t *callback_entry;
    unsigned int entry_index;
    unsigned int callback_index;
    unsigned char handled_entries[CTR_MPACK_MAX_MAP_ENTRY_COUNT];
    cfl_sds_t key_name;
    int result;

    if (CTR_MPACK_MAX_MAP_ENTRY_COUNT < entry_count) {
        return CTR_MPACK_CORRUPT_INPUT_DATA_ERROR;
    }

    result = 0;
    memset(handled_entries, 0, sizeof(handled_entries));

    for (entry_index = 0; 0 == result && entry_index < entry_count; entry_index++) {
        result = ctr_mpack_consume_string_tag(reader, &key_name);

        if (CTR_MPACK_SUCCESS == result) {
            callback_entry = callback_list;
            callback_index = 0;
            result = CTR_MPACK_UNEXPECTED_KEY_ERROR;

            while (CTR_MPACK_UNEXPECTED_KEY_ERROR == result &&
                   (void *)0 != callback_entry->identifier) {
                if (0 == strcmp(callback_entry->identifier, key_name)) {
                    if (handled_entries[callback_index]) {
                        result = CTR_MPACK_CORRUPT_INPUT_DATA_ERROR;
                    }
                    else {
                        handled_entries[callback_index] = 1;
                        result = callback_entry->handler(reader, entry_index, context);
                    }
                }
                callback_entry++;
                callback_index++;
            }

            cfl_sds_destroy(key_name);
        }
    }

    return result;
}
"#;

#[test]
fn ctr_mpack_unpack_map_discharged_under_shipped_ctraces_contracts() {
    if !clang_available() {
        return;
    }
    let contracts = load_shipped_ctraces_contracts();
    assert!(
        contracts
            .relational_contract("ctr_mpack_consume_string_tag")
            .is_some(),
        "ctraces/resource_mpack_core.qv must declare a relational contract for ctr_mpack_consume_string_tag"
    );
    assert!(
        contracts
            .relational_contract("ctr_mpack_consume_string_or_nil_tag")
            .is_some(),
        "ctraces/mpack_string_out.qv must declare a relational contract for ctr_mpack_consume_string_or_nil_tag"
    );

    // 1. Extern writer declaration.
    let extern_src = format!(
        "{CTR_MPACK_UNPACK_MAP_HEADER}\n{CTR_MPACK_CONSUME_STRING_TAG_DECL}\n{CTR_MPACK_UNPACK_MAP_BODY}"
    );
    let extern_obs = uninit_observations(&extern_src, "ctr_mpack_unpack_map", &contracts);
    assert!(
        extern_obs.is_empty(),
        "ctr_mpack_unpack_map with standing relational contract (extern) should have 0 UninitializedCallArgument rows, got: {extern_obs:?}"
    );

    // 2. Same-TU writer definition (as in `lib/ctraces/src/ctr_mpack_utils.c`).
    let same_tu_src = format!(
        "{CTR_MPACK_UNPACK_MAP_HEADER}\n{CTR_MPACK_CONSUME_STRING_TAG_DEF}\n{CTR_MPACK_UNPACK_MAP_BODY}"
    );
    let same_tu_obs = uninit_observations(&same_tu_src, "ctr_mpack_unpack_map", &contracts);
    assert!(
        same_tu_obs.is_empty(),
        "ctr_mpack_unpack_map with standing relational contract (same-TU) should have 0 UninitializedCallArgument rows, got: {same_tu_obs:?}"
    );
}

#[test]
fn ctr_decode_msgpack_and_cmt_mpack_shapes_discharged_under_shipped_contracts() {
    if !clang_available() {
        return;
    }
    // `ctr_decode_msgpack.c` shape (`ctr_mpack_consume_string_or_nil_tag`).
    let ctraces = load_shipped_ctraces_contracts();
    let decode_src = r#"
typedef char *cfl_sds_t;
typedef struct mpack_reader_t { int dummy; } mpack_reader_t;
#define CTR_MPACK_SUCCESS 0
int ctr_mpack_consume_string_or_nil_tag(mpack_reader_t *reader, cfl_sds_t *output_buffer);
void *ctr_id_from_base16(const char *s, __SIZE_TYPE__ len);
void cfl_sds_destroy(cfl_sds_t s);
int unpack_link_trace_id(mpack_reader_t *reader)
{
    cfl_sds_t value;
    int result;
    result = ctr_mpack_consume_string_or_nil_tag(reader, &value);
    if (result == CTR_MPACK_SUCCESS) {
        if (value != (void *)0) {
            (void)ctr_id_from_base16(value, 32);
            cfl_sds_destroy(value);
        }
    }
    return result;
}
"#;
    let decode_obs = uninit_observations(decode_src, "unpack_link_trace_id", &ctraces);
    assert!(
        decode_obs.is_empty(),
        "unpack_link_trace_id under shipped ctraces/mpack_string_out.qv should have 0 UninitializedCallArgument rows, got: {decode_obs:?}"
    );

    // `cmt_mpack_utils.c` shape (`cmt_mpack_consume_string_tag`).
    let cmetrics = load_shipped_cmetrics_contracts();
    assert!(
        cmetrics
            .relational_contract("cmt_mpack_consume_string_tag")
            .is_some(),
        "cmetrics/mpack_string_out.qv must declare a relational contract for cmt_mpack_consume_string_tag"
    );
    let cmt_src = r#"
typedef char *cfl_sds_t;
typedef struct mpack_reader_t { int dummy; } mpack_reader_t;
typedef int (*cmt_handler_fn_t)(mpack_reader_t *reader, __SIZE_TYPE__ index, void *context);
struct cmt_cb_t { const char *identifier; cmt_handler_fn_t handler; };
#define CMT_MPACK_SUCCESS 0
#define CMT_MPACK_UNEXPECTED_KEY_ERROR 9
int cmt_mpack_consume_string_tag(mpack_reader_t *reader, cfl_sds_t *output_buffer);
int strcmp(const char *a, const char *b);
void cfl_sds_destroy(cfl_sds_t s);
int cmt_mpack_unpack_map(mpack_reader_t *reader, struct cmt_cb_t *list, void *ctx, unsigned int n)
{
    struct cmt_cb_t *cb;
    unsigned int i;
    cfl_sds_t key_name;
    int result = 0;
    for (i = 0; 0 == result && i < n; i++) {
        result = cmt_mpack_consume_string_tag(reader, &key_name);
        if (CMT_MPACK_SUCCESS == result) {
            cb = list;
            result = CMT_MPACK_UNEXPECTED_KEY_ERROR;
            while (CMT_MPACK_UNEXPECTED_KEY_ERROR == result && (void *)0 != cb->identifier) {
                if (0 == strcmp(cb->identifier, key_name)) {
                    result = cb->handler(reader, i, ctx);
                }
                cb++;
            }
            cfl_sds_destroy(key_name);
        }
    }
    return result;
}
"#;
    let cmt_obs = uninit_observations(cmt_src, "cmt_mpack_unpack_map", &cmetrics);
    assert!(
        cmt_obs.is_empty(),
        "cmt_mpack_unpack_map under shipped cmetrics/mpack_string_out.qv should have 0 UninitializedCallArgument rows, got: {cmt_obs:?}"
    );
}

#[test]
fn cycle19_manifest_and_withdrawn_or_withheld_contracts_fail_closed() {
    if !clang_available() {
        return;
    }
    // The `current` route's default profile manifest (`cycle19-resource-contracts.json`)
    // omits `ctraces/mpack_string_out.qv`, `ctraces/resource_mpack_core.qv`, and
    // `cmetrics/mpack_string_out.qv`, so none of the three relational contracts is in force.
    let manifest_path = repo_root().join("cycle19-resource-contracts.json");
    let cycle19 = load_resource_contract_manifest(&manifest_path).unwrap();
    for callee in [
        "ctr_mpack_consume_string_tag",
        "ctr_mpack_consume_string_or_nil_tag",
        "cmt_mpack_consume_string_tag",
    ] {
        assert!(
            cycle19.relational_contract(callee).is_none(),
            "cycle19-resource-contracts.json does not load relational contract for `{callee}`"
        );
    }

    let extern_src = format!(
        "{CTR_MPACK_UNPACK_MAP_HEADER}\n{CTR_MPACK_CONSUME_STRING_TAG_DECL}\n{CTR_MPACK_UNPACK_MAP_BODY}"
    );
    let cycle19_obs = uninit_observations(&extern_src, "ctr_mpack_unpack_map", &cycle19);
    assert_eq!(
        cycle19_obs.len(),
        2,
        "under cycle19 (no relational contract), both strcmp and cfl_sds_destroy must stay UninitializedCallArgument, got: {cycle19_obs:?}"
    );

    // Withdrawn relational contract (e.g., body validation withdrawal) fails closed.
    let mut withdrawn = load_shipped_ctraces_contracts();
    withdrawn.withdraw_relational(
        "ctr_mpack_consume_string_tag",
        "body contradicts declaration".to_owned(),
    );
    let withdrawn_obs = uninit_observations(&extern_src, "ctr_mpack_unpack_map", &withdrawn);
    assert_eq!(
        withdrawn_obs.len(),
        2,
        "withdrawn relational contract must fail closed on both uses, got: {withdrawn_obs:?}"
    );

    // Pin-mismatched relational contract (withheld by contract_revision on an unpinned revision)
    // fails closed.
    let mut pin_withheld = load_shipped_ctraces_contracts();
    pin_withheld
        .withhold_for_pin_mismatch(
            "ctr_mpack_consume_string_tag",
            "ctraces/resource_mpack_core.qv".to_owned(),
            PinMismatchReason::SourceChanged,
            None,
            "body sha256 differs from pinned revision".to_owned(),
        )
        .unwrap();
    let pin_obs = uninit_observations(&extern_src, "ctr_mpack_unpack_map", &pin_withheld);
    assert_eq!(
        pin_obs.len(),
        2,
        "pin-mismatched relational contract must fail closed on both uses, got: {pin_obs:?}"
    );

    // Body-refuted relational contract (C06.4 phase 2 `refuted_by_body`) must
    // also fail closed at every call site even though the entry remains in
    // `contracts.relational` for checking its defining body.
    let mut refuted = load_shipped_ctraces_contracts();
    let mut table = RefutationTable::new();
    table.insert(
        "ctr_mpack_consume_string_tag".to_owned(),
        vec![ContractRefutation {
            unit: "lib/ctraces/src/ctr_mpack_utils.c".to_owned(),
            kind: RefutationKind::CustodyDuty,
            clause: "resource_on_return(eq, 0, resource_out(output_buffer, nonnull))".to_owned(),
            origin: Some("ctr_mpack_utils.c:245".to_owned()),
            reason: "body contradicts declaration".to_owned(),
        }],
    );
    refuted.set_refuted_by_body(&table);
    let refuted_obs = uninit_observations(&extern_src, "ctr_mpack_unpack_map", &refuted);
    assert_eq!(
        refuted_obs.len(),
        2,
        "body-refuted relational contract must fail closed on both uses, got: {refuted_obs:?}"
    );
}

#[test]
fn strict_negative_controls_keep_uninitialized_call_argument() {
    if !clang_available() {
        return;
    }
    let contracts = load_shipped_ctraces_contracts();
    let controls: &[(&str, &str)] = &[
        (
            "unguarded_use",
            r#"
int subject(mpack_reader_t *reader)
{
    cfl_sds_t key_name;
    int result = ctr_mpack_consume_string_tag(reader, &key_name);
    cfl_sds_destroy(key_name);
    return result;
}
"#,
        ),
        (
            "wrong_branch_ne_zero",
            r#"
int subject(mpack_reader_t *reader)
{
    cfl_sds_t key_name;
    int result = ctr_mpack_consume_string_tag(reader, &key_name);
    if (CTR_MPACK_SUCCESS != result) {
        cfl_sds_destroy(key_name);
    }
    return result;
}
"#,
        ),
        (
            "loop_carried_uninit_before_writer",
            r#"
int subject(mpack_reader_t *reader, unsigned int n)
{
    cfl_sds_t key_name;
    unsigned int i;
    int result = 0;
    for (i = 0; i < n; i++) {
        if (i > 0) {
            cfl_sds_destroy(key_name);
        }
        result = ctr_mpack_consume_string_tag(reader, &key_name);
    }
    return result;
}
"#,
        ),
        (
            "loop_carried_conditional_writer_stale_status",
            r#"
int subject(mpack_reader_t *reader, struct ctr_mpack_map_entry_callback_t *list, unsigned int n, int flag)
{
    cfl_sds_t key_name;
    unsigned int i;
    int result = 0;
    for (i = 0; i < n; i++) {
        if (flag) {
            result = ctr_mpack_consume_string_tag(reader, &key_name);
        }
        if (CTR_MPACK_SUCCESS == result) {
            struct ctr_mpack_map_entry_callback_t *cb = list;
            while ((void *)0 != cb->identifier) {
                (void)strcmp(cb->identifier, key_name);
                cb++;
            }
        }
    }
    return result;
}
"#,
        ),
        (
            "overwritten_status_before_check",
            r#"
int subject(mpack_reader_t *reader)
{
    cfl_sds_t key_name;
    int result = ctr_mpack_consume_string_tag(reader, &key_name);
    result = other_status();
    if (CTR_MPACK_SUCCESS == result) {
        cfl_sds_destroy(key_name);
    }
    return result;
}
"#,
        ),
    ];

    for (name, body) in controls {
        let src =
            format!("{CTR_MPACK_UNPACK_MAP_HEADER}\n{CTR_MPACK_CONSUME_STRING_TAG_DECL}\n{body}");
        let obs = uninit_observations(&src, "subject", &contracts);
        assert!(
            !obs.is_empty(),
            "negative control `{name}` must report UninitializedCallArgument, got none"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/uninit_arg_relational_contract.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "uninit_arg_relational_contract",
        "each fixture function",
        "uninit_arg_relational_contract",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "ctraces/resource_mpack_core.qv",
                include_str!(
                    "../../../providers/quirin-provider-ctraces/contracts/ctraces/resource_mpack_core.qv"
                ),
            ),
            (
                "ctraces/mpack_string_out.qv",
                include_str!(
                    "../../../providers/quirin-provider-ctraces/contracts/ctraces/mpack_string_out.qv"
                ),
            ),
            (
                "cmetrics/mpack_string_out.qv",
                include_str!(
                    "../../../providers/quirin-provider-cmetrics/contracts/cmetrics/mpack_string_out.qv"
                ),
            ),
        ]),
        &[
            (
                "ctr_mpack_unpack_map_discharged_under_shipped_ctraces_contracts",
                ctr_mpack_unpack_map_discharged_under_shipped_ctraces_contracts as fn(),
            ),
            (
                "ctr_decode_msgpack_and_cmt_mpack_shapes_discharged_under_shipped_contracts",
                ctr_decode_msgpack_and_cmt_mpack_shapes_discharged_under_shipped_contracts
                    as fn(),
            ),
            (
                "cycle19_manifest_and_withdrawn_or_withheld_contracts_fail_closed",
                cycle19_manifest_and_withdrawn_or_withheld_contracts_fail_closed as fn(),
            ),
            (
                "strict_negative_controls_keep_uninitialized_call_argument",
                strict_negative_controls_keep_uninitialized_call_argument as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/uninit_arg_relational_contract.verdicts.lock"
    ));
}
