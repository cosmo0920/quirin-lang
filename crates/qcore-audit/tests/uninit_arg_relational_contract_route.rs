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

//! Card **UNINIT-ARG-RELATIONAL-CONTRACT-NOT-APPLIED** (route contract set):
//! Verify directly against `contract/profiles/fluent-bit/core-library-providers.json`
//! and the `quirin-provider-ctraces` / `quirin-provider-cmetrics` resource views
//! that the `core-throttle` route selects `ctraces/resource_mpack_core.qv`,
//! `ctraces/mpack_string_out.qv`, and `cmetrics/mpack_string_out.qv`, that
//! loading their full resource views produces standing relational contracts for
//! `ctr_mpack_consume_string_tag`, `ctr_mpack_consume_string_or_nil_tag`, and
//! `cmt_mpack_consume_string_tag`, and that `ctr_mpack_utils.c:424,438`
//! discharges cleanly when the contract stands and fails closed when refuted via
//! `qcore_audit::refuted_contracts::with_table`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_audit::providers::LibraryProvidersFile;
use qcore_audit::refuted_contracts;
use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::index_extent::source_observations::ObservationKind;
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract_refutation::{ContractRefutation, RefutationKind, RefutationTable};
use serde_json::Value;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-uninit-arg-relational-route-{}-{}",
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

fn clang_available() -> bool {
    let unit = C11TranslationUnit {
        source: "int probe(void) { return 0; }\n",
        ..Default::default()
    };
    prepare_translation_unit(&unit)
        .preprocessed_source()
        .is_ok()
}

/// Read every module in a provider crate's declared `resource_view` from its
/// `quirin-provider-settings.json` (the exact module list selected by
/// `core-library-providers.json`).
fn load_provider_resource_view(provider_dir: &Path) -> BTreeMap<String, String> {
    let settings_text =
        fs::read_to_string(provider_dir.join("quirin-provider-settings.json")).unwrap();
    let settings: Value = serde_json::from_str(&settings_text).unwrap();
    let mut sources = BTreeMap::new();
    let entry = &settings["crate"];
    let contracts_root = entry["contracts"].as_str().unwrap_or("contracts");
    let view = entry["resource_view"]
        .as_array()
        .expect("provider crate must declare resource_view[]");
    for module in view {
        let rel = module.as_str().unwrap();
        let path = provider_dir.join(contracts_root).join(rel);
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        sources.insert(rel.to_owned(), text);
    }
    sources
}

/// Exact LLP64-safe `ctr_mpack_utils.c:424,438` shape (`ctr_mpack_unpack_map`).
const CTR_MPACK_UNPACK_MAP_SRC: &str = r#"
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
int ctr_mpack_consume_string_tag(mpack_reader_t *reader, cfl_sds_t *output_buffer);
int strcmp(const char *a, const char *b);
void cfl_sds_destroy(cfl_sds_t s);
void *memset(void *dst, int c, __SIZE_TYPE__ n);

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
fn core_throttle_library_providers_load_relational_mpack_contracts_and_discharge_unpack_map() {
    let root = repo_root();
    let cfg_path = root.join("contract/profiles/fluent-bit/core-library-providers.json");
    let fb_file =
        LibraryProvidersFile::load(&cfg_path).expect("core-library-providers.json must parse");

    // 1. Confirm `core-library-providers.json` wires `quirin-provider-ctraces`
    //    into `ctraces` and `quirin-provider-cmetrics` into `cmetrics`.
    assert!(
        fb_file.libraries["ctraces"]
            .providers
            .iter()
            .any(|p| p == "quirin-provider-ctraces"),
        "core-library-providers.json must select quirin-provider-ctraces for ctraces"
    );
    assert!(
        fb_file.libraries["cmetrics"]
            .providers
            .iter()
            .any(|p| p == "quirin-provider-cmetrics"),
        "core-library-providers.json must select quirin-provider-cmetrics for cmetrics"
    );

    // 2. Load the exact resource views of `quirin-provider-ctraces` and
    //    `quirin-provider-cmetrics` and verify the three relational contracts
    //    from UNINIT-ARG-CENSUS stand in `ResourceContracts::relational()`.
    let mut sources = load_provider_resource_view(&root.join("providers/quirin-provider-ctraces"));
    sources.extend(load_provider_resource_view(
        &root.join("providers/quirin-provider-cmetrics"),
    ));
    assert!(sources.contains_key("ctraces/resource_mpack_core.qv"));
    assert!(sources.contains_key("ctraces/mpack_string_out.qv"));
    assert!(sources.contains_key("cmetrics/mpack_string_out.qv"));

    let contracts = load_resource_contract_sources(&sources)
        .expect("ctraces and cmetrics resource views must load");
    for callee in [
        "ctr_mpack_consume_string_tag",
        "ctr_mpack_consume_string_or_nil_tag",
        "cmt_mpack_consume_string_tag",
    ] {
        let rel = contracts.relational_contract(callee).unwrap_or_else(|| {
            panic!("resource view must carry relational contract for `{callee}`")
        });
        assert!(
            rel.withdrawn.is_none(),
            "relational contract for `{callee}` must stand"
        );
    }

    if !clang_available() {
        return;
    }

    // 3. Standing contract discharges `ctr_mpack_unpack_map` cleanly (0 rows).
    let run_unpack_map = |env: &qcore_schemas::contract::ResourceContracts| -> Vec<String> {
        let scratch = Scratch::new();
        let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
        let unit = C11TranslationUnit {
            source: CTR_MPACK_UNPACK_MAP_SRC,
            ..Default::default()
        };
        let receipt = extract_prepared_unit(
            &store,
            prepare_translation_unit(&unit),
            "ctr_mpack_utils.c",
            "core-throttle-options",
            env,
        )
        .unwrap();
        let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
        let leaf = manifest
            .functions
            .iter()
            .find(|leaf| leaf.function == "ctr_mpack_unpack_map")
            .expect("ctr_mpack_unpack_map must be reviewed");
        leaf.source_observations
            .iter()
            .filter(|obs| obs.kind == ObservationKind::UninitializedCallArgument)
            .map(|obs| obs.message.clone())
            .collect()
    };

    let standing_obs = run_unpack_map(&contracts);
    assert!(
        standing_obs.is_empty(),
        "ctr_mpack_unpack_map must have 0 UninitializedCallArgument rows under core-throttle's ctraces view, got: {standing_obs:?}"
    );

    // 4. Phase-2 body refutation (`refuted_contracts::with_table`) must retain
    //    relational refutations and fail closed on both uses.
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
    let refuted = refuted_contracts::with_table(&contracts, &table);
    assert!(
        refuted
            .refuted_by_body()
            .contains_key("ctr_mpack_consume_string_tag"),
        "refuted_contracts::with_table must keep relational declarations in refuted_by_body"
    );
    let refuted_obs = run_unpack_map(&refuted);
    assert_eq!(
        refuted_obs.len(),
        2,
        "phase-2 body-refuted relational contract must fail closed on both uses, got: {refuted_obs:?}"
    );
}
