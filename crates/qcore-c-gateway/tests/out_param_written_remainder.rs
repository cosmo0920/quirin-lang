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

//! Card OUT-PARAM-UNCONDITIONAL-WRITERS-REMAINDER: verifies that the shipped
//! provider `resource_written` contracts for the reviewed census class-B
//! unconditional writers discharge `UninitializedCallArgument`, while partial
//! writers (`memcpy`, `rd_slice_get_iov`'s `iovs` buffer) remain fail-closed
//! (`Unknown`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::function_fragment::{BinaryFragmentStore, extract_prepared_unit};
use qcore_c_gateway::function_linker::{ExternalLinkPremise, link_audit};
use qcore_c_gateway::index_extent::source_observations::ObservationKind;
use qcore_c_gateway::legacy_c::{C11TranslationUnit, prepare_translation_unit};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::verdict::Verdict;

const CIO_FILE_QV: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/cio_file.qv");
const LIBRDKAFKA_CLIENT_QV: &str =
    include_str!("../../../providers/qcore-provider-librdkafka/contracts/librdkafka/client.qv");
const LIBRDKAFKA_INLINES_QV: &str = include_str!(
    "../../../providers/qcore-provider-librdkafka/contracts/librdkafka/header_inlines.qv"
);
const LIBC_STRING_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/string.qv");

const HARNESS_QV: &str = "module contract;

extern fn sink_u32(v: u32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn sink_i32(v: i32) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn sink_size(v: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(v);
    ensures normal resource_return_none();
};

extern fn sink_ptr(p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn sink_release(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn sink_release_pp(p: ptr<mut, ptr<mut, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn sink_release_cpp(p: ptr<mut, ptr<const, u8>>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

const SOURCE: &str = r#"
void cio_file_calculate_checksum(void *cf, unsigned int *out);
void calculate_checksum_len(void *cf, __SIZE_TYPE__ content_length, unsigned int *out);
void rd_kafka_curr_msgs_get(void *rk, unsigned int *cntp, __SIZE_TYPE__ *sizep);
char **rd_string_split(const char *input, char sep, unsigned char skip_empty, __SIZE_TYPE__ *cntp);
const char **rd_kafka_anyconf_dump(int scope, const void *conf, __SIZE_TYPE__ *cntp,
                                   unsigned char only_modified, unsigned char redact_sensitive);
void rd_kafka_oidc_client_credentials_build_post_fields(const char *scope,
                                                        char **post_fields,
                                                        __SIZE_TYPE__ *post_fields_size);
void *rd_kafka_AuthorizedOperations_parse(int authorized_operations, int *cntp);
const void **rd_kafka_ConfigResource_configs(const void *config, __SIZE_TYPE__ *cntp);
__SIZE_TYPE__ rd_slice_get_iov(const void *slice, void *iovs, __SIZE_TYPE__ *iovcntp,
                               __SIZE_TYPE__ iov_max, __SIZE_TYPE__ size_max);
void *memcpy(void *dest, const void *src, __SIZE_TYPE__ n);

void sink_u32(unsigned int v);
void sink_i32(int v);
void sink_size(__SIZE_TYPE__ v);
void sink_ptr(const void *p);
void sink_release(void *p);
void sink_release_pp(char **p);
void sink_release_cpp(const char **p);

/* Positive controls: unconditional whole-object writers discharge UninitializedCallArgument. */
void test_cio_file_calculate_checksum(void *cf) {
    unsigned int crc;
    cio_file_calculate_checksum(cf, &crc);
    sink_u32(crc);
}

void test_calculate_checksum_len(void *cf) {
    unsigned int crc;
    calculate_checksum_len(cf, 16, &crc);
    sink_u32(crc);
}

void test_rd_kafka_curr_msgs_get(void *rk) {
    unsigned int cnt;
    __SIZE_TYPE__ size;
    rd_kafka_curr_msgs_get(rk, &cnt, &size);
    sink_u32(cnt);
    sink_size(size);
}

void test_rd_string_split(const char *input) {
    __SIZE_TYPE__ cnt;
    char **parts = rd_string_split(input, ',', 1, &cnt);
    sink_size(cnt);
    sink_release_pp(parts);
}

void test_rd_kafka_anyconf_dump(const void *conf) {
    __SIZE_TYPE__ cnt;
    const char **arr = rd_kafka_anyconf_dump(1, conf, &cnt, 0, 0);
    sink_size(cnt);
    sink_release_cpp(arr);
}

void test_rd_kafka_oidc_build_post_fields(const char *scope) {
    char *post_fields;
    __SIZE_TYPE__ post_fields_size;
    rd_kafka_oidc_client_credentials_build_post_fields(scope, &post_fields, &post_fields_size);
    sink_ptr(post_fields);
    sink_size(post_fields_size);
    sink_release(post_fields);
}

void test_rd_kafka_authorized_operations_parse(int ops) {
    int cnt;
    void *arr = rd_kafka_AuthorizedOperations_parse(ops, &cnt);
    sink_i32(cnt);
    sink_release(arr);
}

void test_rd_kafka_config_resource_configs(const void *cfg) {
    __SIZE_TYPE__ cnt;
    const void **entries = rd_kafka_ConfigResource_configs(cfg, &cnt);
    sink_size(cnt);
    (void) entries;
}

void test_rd_slice_get_iov_cnt(const void *slice, void *iovs) {
    __SIZE_TYPE__ iov_cnt;
    rd_slice_get_iov(slice, iovs, &iov_cnt, 4, 64);
    sink_size(iov_cnt);
}

/* Negative controls: partial writers MUST stay fail-closed (Unknown). */
void test_memcpy_stays_unknown(const void *src, __SIZE_TYPE__ n) {
    unsigned int dst;
    memcpy(&dst, src, n);
    sink_u32(dst);
}

void test_rd_slice_get_iov_partial_buf_stays_unknown(const void *slice) {
    unsigned int iov_slot;
    __SIZE_TYPE__ iov_cnt;
    rd_slice_get_iov(slice, &iov_slot, &iov_cnt, 1, 64);
    sink_u32(iov_slot);
}
"#;

const POSITIVE: [&str; 9] = [
    "test_cio_file_calculate_checksum",
    "test_calculate_checksum_len",
    "test_rd_kafka_curr_msgs_get",
    "test_rd_string_split",
    "test_rd_kafka_anyconf_dump",
    "test_rd_kafka_oidc_build_post_fields",
    "test_rd_kafka_authorized_operations_parse",
    "test_rd_kafka_config_resource_configs",
    "test_rd_slice_get_iov_cnt",
];

const NEGATIVE: [&str; 2] = [
    "test_memcpy_stays_unknown",
    "test_rd_slice_get_iov_partial_buf_stays_unknown",
];

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!(
            "qcore-out-param-written-remainder-{}-{}",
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

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent out-parameter written remainder test: {reason}");
            false
        }
    }
}

fn load_shipped_contracts() -> qcore_schemas::contract::ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("chunkio/cio_file.qv".to_owned(), CIO_FILE_QV.to_owned()),
        (
            "librdkafka/client.qv".to_owned(),
            LIBRDKAFKA_CLIENT_QV.to_owned(),
        ),
        (
            "librdkafka/header_inlines.qv".to_owned(),
            LIBRDKAFKA_INLINES_QV.to_owned(),
        ),
        ("libc/string.qv".to_owned(), LIBC_STRING_QV.to_owned()),
        ("harness.qv".to_owned(), HARNESS_QV.to_owned()),
    ]))
    .expect("shipped provider contracts load")
}

#[test]
fn shipped_provider_written_clauses_match_verified_writers_and_exclude_partial_writers() {
    let contracts = load_shipped_contracts();
    let fns = contracts.functions();

    assert!(fns["cio_file_calculate_checksum"].writes_on_every_return(1));
    assert!(!fns["cio_file_calculate_checksum"].writes_on_every_return(0));

    assert!(fns["calculate_checksum_len"].writes_on_every_return(2));
    assert!(!fns["calculate_checksum_len"].writes_on_every_return(0));

    assert!(fns["rd_kafka_curr_msgs_get"].writes_on_every_return(1));
    assert!(fns["rd_kafka_curr_msgs_get"].writes_on_every_return(2));
    assert!(!fns["rd_kafka_curr_msgs_get"].writes_on_every_return(0));

    assert!(fns["rd_string_split"].writes_on_every_return(3));
    assert!(fns["rd_kafka_anyconf_dump"].writes_on_every_return(2));
    assert!(fns["rd_kafka_oidc_client_credentials_build_post_fields"].writes_on_every_return(2));
    assert!(!fns["rd_kafka_oidc_client_credentials_build_post_fields"].writes_on_every_return(1));
    assert!(fns["rd_kafka_AuthorizedOperations_parse"].writes_on_every_return(1));
    assert!(fns["rd_kafka_ConfigResource_configs"].writes_on_every_return(1));

    assert!(fns["rd_slice_get_iov"].writes_on_every_return(2));
    assert!(
        !fns["rd_slice_get_iov"].writes_on_every_return(1),
        "rd_slice_get_iov fills iovs only up to iovcnt <= iov_max"
    );

    assert!(
        fns["memcpy"].written.is_empty(),
        "memcpy writes n bytes, not necessarily the whole destination object"
    );
}

#[test]
fn shipped_unconditional_writers_discharge_and_partial_writers_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_shipped_contracts();
    let scratch = Scratch::new();
    let store = BinaryFragmentStore::new(&scratch.0, MAX_OBJECT_BYTES).unwrap();
    let unit = C11TranslationUnit {
        source: SOURCE,
        ..Default::default()
    };
    let receipt = extract_prepared_unit(
        &store,
        prepare_translation_unit(&unit),
        "written_remainder.c",
        "options",
        &contracts,
    )
    .expect("fixture extracts");
    let manifest = store.read_manifest(&receipt.manifest_id).unwrap();
    let report = link_audit(
        &store,
        std::slice::from_ref(&manifest),
        &contracts,
        &ExternalLinkPremise::default(),
    )
    .unwrap();

    for name in POSITIVE.into_iter().chain(NEGATIVE) {
        let leaf = &report.units[0].functions[name];
        // The published verdict: an open source observation is never Safe.
        let verdict = if leaf.verdict == Verdict::Safe && !leaf.source_observations.is_empty() {
            Verdict::Unknown
        } else {
            leaf.verdict
        };
        verdict_lock::record_running_case(
            &format!("// function: {name}\n{SOURCE}"),
            &format!("{verdict:?}"),
            leaf.source_observations
                .iter()
                .map(|obs| format!("{:?}: {}", obs.kind, obs.message))
                .collect(),
        );
    }

    for name in POSITIVE {
        let leaf = &report.units[0].functions[name];
        assert_eq!(
            leaf.verdict,
            Verdict::Safe,
            "{name} custody verdict should be Safe"
        );
        assert!(
            leaf.source_observations.is_empty(),
            "{name} should have no source observations, got: {:?}",
            leaf.source_observations
        );
    }

    for name in NEGATIVE {
        let leaf = &report.units[0].functions[name];
        assert!(
            leaf.source_observations
                .iter()
                .any(|obs| obs.kind == ObservationKind::UninitializedCallArgument),
            "{name} must keep UninitializedCallArgument, got: {:?}",
            leaf.source_observations
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/out_param_written_remainder.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "out_param_written_remainder",
        "each function",
        "out_param_written_remainder",
        &verdict_lock::canonical_contracts_sha256(&[
            ("chunkio/cio_file.qv", CIO_FILE_QV),
            ("librdkafka/client.qv", LIBRDKAFKA_CLIENT_QV),
            ("librdkafka/header_inlines.qv", LIBRDKAFKA_INLINES_QV),
            ("libc/string.qv", LIBC_STRING_QV),
            ("harness.qv", HARNESS_QV),
        ]),
        &[
            (
                "shipped_provider_written_clauses_match_verified_writers_and_exclude_partial_writers",
                shipped_provider_written_clauses_match_verified_writers_and_exclude_partial_writers
                    as fn(),
            ),
            (
                "shipped_unconditional_writers_discharge_and_partial_writers_stay_unknown",
                shipped_unconditional_writers_discharge_and_partial_writers_stay_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/out_param_written_remainder.verdicts.lock"
    ));
}
