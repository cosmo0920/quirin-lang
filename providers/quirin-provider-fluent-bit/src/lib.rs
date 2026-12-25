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

//! Shared Quirin contract modules for Fluent Bit application code (input chunks, routing, hash tables, logging, memory, strings, time).
//!
//! The `.qcore` sources under this crate's `contracts/` are canonical: the
//! corpus index `contract/corpus.json` names that directory as one of its
//! roots, and every consumer selects the modules it needs explicitly. This
//! crate is data only; it links no provider runtime and installs nothing.

/// The crate's contract-inheritance namespace (card CONTRACT-INHERIT-ADOPTION):
/// the package name without `quirin-provider-`, `-` read as `_`. A parent
/// this crate owns is written `fluent_bit::NAME`. Recorded here, checked
/// against the derivation rule by this crate's tests, and carried into
/// `providers/contract-load-path.json`, where the load path checks it again.
pub const NAMESPACE: &str = "fluent_bit";

use std::path::{Path, PathBuf};

/// Path segments under `contracts/` for Fluent Bit core (`src/`) custody
/// modules.
pub const CORE_CUSTODY_ROOT: &[&str] = &["fluent_bit"];

/// Path segments under `contracts/` for Fluent Bit plugin (`plugins/`) custody
/// modules.
pub const PLUGINS_CUSTODY_ROOT: &[&str] = &["fluent_bit", "plugins"];

/// Join [`CORE_CUSTODY_ROOT`] with one or more relative path segments using
/// platform-native path separators.
#[must_use]
pub fn core_custody_path(segments: &[&str]) -> PathBuf {
    CORE_CUSTODY_ROOT
        .iter()
        .chain(segments.iter())
        .collect::<PathBuf>()
}

/// Join [`PLUGINS_CUSTODY_ROOT`] with one or more relative path segments using
/// platform-native path separators.
#[must_use]
pub fn plugin_custody_path(segments: &[&str]) -> PathBuf {
    PLUGINS_CUSTODY_ROOT
        .iter()
        .chain(segments.iter())
        .collect::<PathBuf>()
}

/// Resolve a relative segment slice under `contracts_dir` into a
/// platform-native [`PathBuf`].
#[must_use]
pub fn contract_disk_path(contracts_dir: &Path, segments: &[&str]) -> PathBuf {
    let mut path = contracts_dir.to_path_buf();
    for segment in segments {
        path.push(segment);
    }
    path
}

/// Whether a logical contract path belongs to Fluent Bit plugin (`plugins/`)
/// custody modules under [`PLUGINS_CUSTODY_ROOT`].
#[must_use]
pub fn is_plugin_contract(logical_path: &str) -> bool {
    let mut parts = Path::new(logical_path).components();
    for &expected in PLUGINS_CUSTODY_ROOT {
        match parts.next() {
            Some(std::path::Component::Normal(seg)) if seg == expected => {}
            _ => return false,
        }
    }
    parts.next().is_some()
}

/// Whether a logical contract path belongs to Fluent Bit core (`src/`)
/// custody modules under [`CORE_CUSTODY_ROOT`] (excluding
/// [`PLUGINS_CUSTODY_ROOT`]).
#[must_use]
pub fn is_core_contract(logical_path: &str) -> bool {
    if is_plugin_contract(logical_path) {
        return false;
    }
    let mut parts = Path::new(logical_path).components();
    for &expected in CORE_CUSTODY_ROOT {
        match parts.next() {
            Some(std::path::Component::Normal(seg)) if seg == expected => {}
            _ => return false,
        }
    }
    parts.next().is_some()
}

/// The owned modules another contract module may `#include`, sorted: a
/// subset of [`CONTRACTS`]' logical paths. Publishing a module is a
/// deliberate, reviewed act (card CONTRACT-INHERIT-ADOPTION). Card
/// R131-INSTANCE-CONSTRUCTORS (USER DECISION 2026-12-07, option A) publishes
/// the custody-trait module, so that `fluent_bit/input_instance.qv` can bind
/// its `InstanceRegistry` trait through a same-crate include (C15, C04.23.2).
pub const PUBLISHED: &[&str] = &["fluent_bit/instance_registry.qv"];

/// Every contract module this crate owns, as `(logical path, source text)`,
/// sorted by logical path. The logical path is relative to `contracts/`, which
/// is the name `contract/corpus.json` resolves (for example `fluent_bit/hash_table_publication.qv`).
pub const CONTRACTS: &[(&str, &str)] = &[
    (
        "fluent_bit/aws/flb_aws_aggregation.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_aggregation.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_compress.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_compress.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_credentials.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_credentials.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_credentials_ec2.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_credentials_ec2.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_credentials_http.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_credentials_http.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_credentials_process.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_credentials_process.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_credentials_profile.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_credentials_profile.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_credentials_sts.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_credentials_sts.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_error_reporter.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_error_reporter.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_imds.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_imds.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_msk_iam.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_msk_iam.qv"),
    ),
    (
        "fluent_bit/aws/flb_aws_util.qv",
        include_str!("../contracts/fluent_bit/aws/flb_aws_util.qv"),
    ),
    (
        "fluent_bit/blob.qv",
        include_str!("../contracts/fluent_bit/blob.qv"),
    ),
    (
        "fluent_bit/busy_state.qv",
        include_str!("../contracts/fluent_bit/busy_state.qv"),
    ),
    (
        "fluent_bit/cf_env_kv_parser.qv",
        include_str!("../contracts/fluent_bit/cf_env_kv_parser.qv"),
    ),
    (
        "fluent_bit/config_format/cf_ra_cond_ext.qv",
        include_str!("../contracts/fluent_bit/config_format/cf_ra_cond_ext.qv"),
    ),
    (
        "fluent_bit/config_format/flb_cf_fluentbit.qv",
        include_str!("../contracts/fluent_bit/config_format/flb_cf_fluentbit.qv"),
    ),
    (
        "fluent_bit/config_format/flb_cf_yaml.qv",
        include_str!("../contracts/fluent_bit/config_format/flb_cf_yaml.qv"),
    ),
    (
        "fluent_bit/config_format/flb_config_format.qv",
        include_str!("../contracts/fluent_bit/config_format/flb_config_format.qv"),
    ),
    (
        "fluent_bit/downstream_tls_session.qv",
        include_str!("../contracts/fluent_bit/downstream_tls_session.qv"),
    ),
    (
        "fluent_bit/flb-bench-processor_sampling.qv",
        include_str!("../contracts/fluent_bit/flb-bench-processor_sampling.qv"),
    ),
    (
        "fluent_bit/flb_api.qv",
        include_str!("../contracts/fluent_bit/flb_api.qv"),
    ),
    (
        "fluent_bit/flb_base64.qv",
        include_str!("../contracts/fluent_bit/flb_base64.qv"),
    ),
    (
        "fluent_bit/flb_callback.qv",
        include_str!("../contracts/fluent_bit/flb_callback.qv"),
    ),
    (
        "fluent_bit/flb_cfl_ra_key.qv",
        include_str!("../contracts/fluent_bit/flb_cfl_ra_key.qv"),
    ),
    (
        "fluent_bit/flb_cfl_record_accessor.qv",
        include_str!("../contracts/fluent_bit/flb_cfl_record_accessor.qv"),
    ),
    (
        "fluent_bit/flb_chunk_trace.qv",
        include_str!("../contracts/fluent_bit/flb_chunk_trace.qv"),
    ),
    (
        "fluent_bit/flb_compression.qv",
        include_str!("../contracts/fluent_bit/flb_compression.qv"),
    ),
    (
        "fluent_bit/flb_conditionals.qv",
        include_str!("../contracts/fluent_bit/flb_conditionals.qv"),
    ),
    (
        "fluent_bit/flb_config.qv",
        include_str!("../contracts/fluent_bit/flb_config.qv"),
    ),
    (
        "fluent_bit/flb_config_map.qv",
        include_str!("../contracts/fluent_bit/flb_config_map.qv"),
    ),
    (
        "fluent_bit/flb_connection.qv",
        include_str!("../contracts/fluent_bit/flb_connection.qv"),
    ),
    (
        "fluent_bit/flb_coro.qv",
        include_str!("../contracts/fluent_bit/flb_coro.qv"),
    ),
    (
        "fluent_bit/flb_crypto.qv",
        include_str!("../contracts/fluent_bit/flb_crypto.qv"),
    ),
    (
        "fluent_bit/flb_custom.qv",
        include_str!("../contracts/fluent_bit/flb_custom.qv"),
    ),
    (
        "fluent_bit/flb_downstream.qv",
        include_str!("../contracts/fluent_bit/flb_downstream.qv"),
    ),
    (
        "fluent_bit/flb_engine.qv",
        include_str!("../contracts/fluent_bit/flb_engine.qv"),
    ),
    (
        "fluent_bit/flb_env.qv",
        include_str!("../contracts/fluent_bit/flb_env.qv"),
    ),
    (
        "fluent_bit/flb_event.qv",
        include_str!("../contracts/fluent_bit/flb_event.qv"),
    ),
    (
        "fluent_bit/flb_file.qv",
        include_str!("../contracts/fluent_bit/flb_file.qv"),
    ),
    (
        "fluent_bit/flb_file_glob.qv",
        include_str!("../contracts/fluent_bit/flb_file_glob.qv"),
    ),
    (
        "fluent_bit/flb_filter.qv",
        include_str!("../contracts/fluent_bit/flb_filter.qv"),
    ),
    (
        "fluent_bit/flb_fips.qv",
        include_str!("../contracts/fluent_bit/flb_fips.qv"),
    ),
    (
        "fluent_bit/flb_fstore.qv",
        include_str!("../contracts/fluent_bit/flb_fstore.qv"),
    ),
    (
        "fluent_bit/flb_gzip.qv",
        include_str!("../contracts/fluent_bit/flb_gzip.qv"),
    ),
    (
        "fluent_bit/flb_hash.qv",
        include_str!("../contracts/fluent_bit/flb_hash.qv"),
    ),
    (
        "fluent_bit/flb_hash_table.qv",
        include_str!("../contracts/fluent_bit/flb_hash_table.qv"),
    ),
    (
        "fluent_bit/flb_help.qv",
        include_str!("../contracts/fluent_bit/flb_help.qv"),
    ),
    (
        "fluent_bit/flb_hmac.qv",
        include_str!("../contracts/fluent_bit/flb_hmac.qv"),
    ),
    (
        "fluent_bit/flb_http_client.qv",
        include_str!("../contracts/fluent_bit/flb_http_client.qv"),
    ),
    (
        "fluent_bit/flb_http_client_debug.qv",
        include_str!("../contracts/fluent_bit/flb_http_client_debug.qv"),
    ),
    (
        "fluent_bit/flb_http_client_http1.qv",
        include_str!("../contracts/fluent_bit/flb_http_client_http1.qv"),
    ),
    (
        "fluent_bit/flb_http_client_http2.qv",
        include_str!("../contracts/fluent_bit/flb_http_client_http2.qv"),
    ),
    (
        "fluent_bit/flb_http_common.qv",
        include_str!("../contracts/fluent_bit/flb_http_common.qv"),
    ),
    (
        "fluent_bit/flb_http_retry_after.qv",
        include_str!("../contracts/fluent_bit/flb_http_retry_after.qv"),
    ),
    (
        "fluent_bit/flb_input.qv",
        include_str!("../contracts/fluent_bit/flb_input.qv"),
    ),
    (
        "fluent_bit/flb_input_chunk.qv",
        include_str!("../contracts/fluent_bit/flb_input_chunk.qv"),
    ),
    (
        "fluent_bit/flb_input_ingest.qv",
        include_str!("../contracts/fluent_bit/flb_input_ingest.qv"),
    ),
    (
        "fluent_bit/flb_input_log.qv",
        include_str!("../contracts/fluent_bit/flb_input_log.qv"),
    ),
    (
        "fluent_bit/flb_input_metric.qv",
        include_str!("../contracts/fluent_bit/flb_input_metric.qv"),
    ),
    (
        "fluent_bit/flb_input_profiles.qv",
        include_str!("../contracts/fluent_bit/flb_input_profiles.qv"),
    ),
    (
        "fluent_bit/flb_input_thread.qv",
        include_str!("../contracts/fluent_bit/flb_input_thread.qv"),
    ),
    (
        "fluent_bit/flb_input_trace.qv",
        include_str!("../contracts/fluent_bit/flb_input_trace.qv"),
    ),
    (
        "fluent_bit/flb_io.qv",
        include_str!("../contracts/fluent_bit/flb_io.qv"),
    ),
    (
        "fluent_bit/flb_json.qv",
        include_str!("../contracts/fluent_bit/flb_json.qv"),
    ),
    (
        "fluent_bit/flb_json_tree.qv",
        include_str!("../contracts/fluent_bit/flb_json_tree.qv"),
    ),
    (
        "fluent_bit/flb_kafka.qv",
        include_str!("../contracts/fluent_bit/flb_kafka.qv"),
    ),
    (
        "fluent_bit/flb_kernel.qv",
        include_str!("../contracts/fluent_bit/flb_kernel.qv"),
    ),
    (
        "fluent_bit/flb_kv.qv",
        include_str!("../contracts/fluent_bit/flb_kv.qv"),
    ),
    (
        "fluent_bit/flb_lib.qv",
        include_str!("../contracts/fluent_bit/flb_lib.qv"),
    ),
    (
        "fluent_bit/flb_lock.qv",
        include_str!("../contracts/fluent_bit/flb_lock.qv"),
    ),
    (
        "fluent_bit/flb_log.qv",
        include_str!("../contracts/fluent_bit/flb_log.qv"),
    ),
    (
        "fluent_bit/flb_log_event_decoder.qv",
        include_str!("../contracts/fluent_bit/flb_log_event_decoder.qv"),
    ),
    (
        "fluent_bit/flb_log_event_encoder.qv",
        include_str!("../contracts/fluent_bit/flb_log_event_encoder.qv"),
    ),
    (
        "fluent_bit/flb_log_event_encoder_dynamic_field.qv",
        include_str!("../contracts/fluent_bit/flb_log_event_encoder_dynamic_field.qv"),
    ),
    (
        "fluent_bit/flb_log_event_encoder_primitives.qv",
        include_str!("../contracts/fluent_bit/flb_log_event_encoder_primitives.qv"),
    ),
    (
        "fluent_bit/flb_lua.qv",
        include_str!("../contracts/fluent_bit/flb_lua.qv"),
    ),
    (
        "fluent_bit/flb_luajit.qv",
        include_str!("../contracts/fluent_bit/flb_luajit.qv"),
    ),
    (
        "fluent_bit/flb_metrics.qv",
        include_str!("../contracts/fluent_bit/flb_metrics.qv"),
    ),
    (
        "fluent_bit/flb_mp.qv",
        include_str!("../contracts/fluent_bit/flb_mp.qv"),
    ),
    (
        "fluent_bit/flb_mp_preflight.qv",
        include_str!("../contracts/fluent_bit/flb_mp_preflight.qv"),
    ),
    (
        "fluent_bit/flb_network.qv",
        include_str!("../contracts/fluent_bit/flb_network.qv"),
    ),
    (
        "fluent_bit/flb_notification.qv",
        include_str!("../contracts/fluent_bit/flb_notification.qv"),
    ),
    (
        "fluent_bit/flb_oauth2.qv",
        include_str!("../contracts/fluent_bit/flb_oauth2.qv"),
    ),
    (
        "fluent_bit/flb_oauth2_jwt.qv",
        include_str!("../contracts/fluent_bit/flb_oauth2_jwt.qv"),
    ),
    (
        "fluent_bit/flb_output.qv",
        include_str!("../contracts/fluent_bit/flb_output.qv"),
    ),
    (
        "fluent_bit/flb_output_thread.qv",
        include_str!("../contracts/fluent_bit/flb_output_thread.qv"),
    ),
    (
        "fluent_bit/flb_output_throttle.qv",
        include_str!("../contracts/fluent_bit/flb_output_throttle.qv"),
    ),
    (
        "fluent_bit/flb_pack.qv",
        include_str!("../contracts/fluent_bit/flb_pack.qv"),
    ),
    (
        "fluent_bit/flb_pack_json.qv",
        include_str!("../contracts/fluent_bit/flb_pack_json.qv"),
    ),
    (
        "fluent_bit/flb_parser.qv",
        include_str!("../contracts/fluent_bit/flb_parser.qv"),
    ),
    (
        "fluent_bit/flb_parser_decoder.qv",
        include_str!("../contracts/fluent_bit/flb_parser_decoder.qv"),
    ),
    (
        "fluent_bit/flb_parser_limits.qv",
        include_str!("../contracts/fluent_bit/flb_parser_limits.qv"),
    ),
    (
        "fluent_bit/flb_parser_logfmt.qv",
        include_str!("../contracts/fluent_bit/flb_parser_logfmt.qv"),
    ),
    (
        "fluent_bit/flb_parser_ltsv.qv",
        include_str!("../contracts/fluent_bit/flb_parser_ltsv.qv"),
    ),
    (
        "fluent_bit/flb_pipe.qv",
        include_str!("../contracts/fluent_bit/flb_pipe.qv"),
    ),
    (
        "fluent_bit/flb_plugin.qv",
        include_str!("../contracts/fluent_bit/flb_plugin.qv"),
    ),
    (
        "fluent_bit/flb_plugin_proxy.qv",
        include_str!("../contracts/fluent_bit/flb_plugin_proxy.qv"),
    ),
    (
        "fluent_bit/flb_processor.qv",
        include_str!("../contracts/fluent_bit/flb_processor.qv"),
    ),
    (
        "fluent_bit/flb_ra_key.qv",
        include_str!("../contracts/fluent_bit/flb_ra_key.qv"),
    ),
    (
        "fluent_bit/flb_record_accessor.qv",
        include_str!("../contracts/fluent_bit/flb_record_accessor.qv"),
    ),
    (
        "fluent_bit/flb_regex.qv",
        include_str!("../contracts/fluent_bit/flb_regex.qv"),
    ),
    (
        "fluent_bit/flb_reload.qv",
        include_str!("../contracts/fluent_bit/flb_reload.qv"),
    ),
    (
        "fluent_bit/flb_ring_buffer.qv",
        include_str!("../contracts/fluent_bit/flb_ring_buffer.qv"),
    ),
    (
        "fluent_bit/flb_router.qv",
        include_str!("../contracts/fluent_bit/flb_router.qv"),
    ),
    (
        "fluent_bit/flb_router_condition.qv",
        include_str!("../contracts/fluent_bit/flb_router_condition.qv"),
    ),
    (
        "fluent_bit/flb_router_config.qv",
        include_str!("../contracts/fluent_bit/flb_router_config.qv"),
    ),
    (
        "fluent_bit/flb_routes_mask.qv",
        include_str!("../contracts/fluent_bit/flb_routes_mask.qv"),
    ),
    (
        "fluent_bit/flb_scheduler.qv",
        include_str!("../contracts/fluent_bit/flb_scheduler.qv"),
    ),
    (
        "fluent_bit/flb_sds_list.qv",
        include_str!("../contracts/fluent_bit/flb_sds_list.qv"),
    ),
    (
        "fluent_bit/flb_search_bulk.qv",
        include_str!("../contracts/fluent_bit/flb_search_bulk.qv"),
    ),
    (
        "fluent_bit/flb_slist.qv",
        include_str!("../contracts/fluent_bit/flb_slist.qv"),
    ),
    (
        "fluent_bit/flb_snappy.qv",
        include_str!("../contracts/fluent_bit/flb_snappy.qv"),
    ),
    (
        "fluent_bit/flb_socket.qv",
        include_str!("../contracts/fluent_bit/flb_socket.qv"),
    ),
    (
        "fluent_bit/flb_sqldb.qv",
        include_str!("../contracts/fluent_bit/flb_sqldb.qv"),
    ),
    (
        "fluent_bit/flb_storage.qv",
        include_str!("../contracts/fluent_bit/flb_storage.qv"),
    ),
    (
        "fluent_bit/flb_stream.qv",
        include_str!("../contracts/fluent_bit/flb_stream.qv"),
    ),
    (
        "fluent_bit/flb_strptime.qv",
        include_str!("../contracts/fluent_bit/flb_strptime.qv"),
    ),
    (
        "fluent_bit/flb_supervisor.qv",
        include_str!("../contracts/fluent_bit/flb_supervisor.qv"),
    ),
    (
        "fluent_bit/flb_task.qv",
        include_str!("../contracts/fluent_bit/flb_task.qv"),
    ),
    (
        "fluent_bit/flb_thread_pool.qv",
        include_str!("../contracts/fluent_bit/flb_thread_pool.qv"),
    ),
    (
        "fluent_bit/flb_time.qv",
        include_str!("../contracts/fluent_bit/flb_time.qv"),
    ),
    (
        "fluent_bit/flb_time_tz.qv",
        include_str!("../contracts/fluent_bit/flb_time_tz.qv"),
    ),
    (
        "fluent_bit/flb_unescape.qv",
        include_str!("../contracts/fluent_bit/flb_unescape.qv"),
    ),
    (
        "fluent_bit/flb_unicode.qv",
        include_str!("../contracts/fluent_bit/flb_unicode.qv"),
    ),
    (
        "fluent_bit/flb_upstream.qv",
        include_str!("../contracts/fluent_bit/flb_upstream.qv"),
    ),
    (
        "fluent_bit/flb_upstream_ha.qv",
        include_str!("../contracts/fluent_bit/flb_upstream_ha.qv"),
    ),
    (
        "fluent_bit/flb_upstream_node.qv",
        include_str!("../contracts/fluent_bit/flb_upstream_node.qv"),
    ),
    (
        "fluent_bit/flb_uri.qv",
        include_str!("../contracts/fluent_bit/flb_uri.qv"),
    ),
    (
        "fluent_bit/flb_utf8.qv",
        include_str!("../contracts/fluent_bit/flb_utf8.qv"),
    ),
    (
        "fluent_bit/flb_utils.qv",
        include_str!("../contracts/fluent_bit/flb_utils.qv"),
    ),
    (
        "fluent_bit/flb_worker.qv",
        include_str!("../contracts/fluent_bit/flb_worker.qv"),
    ),
    (
        "fluent_bit/flb_zstd.qv",
        include_str!("../contracts/fluent_bit/flb_zstd.qv"),
    ),
    (
        "fluent_bit/fluent-bit.qv",
        include_str!("../contracts/fluent_bit/fluent-bit.qv"),
    ),
    (
        "fluent_bit/fstore_storage.qv",
        include_str!("../contracts/fluent_bit/fstore_storage.qv"),
    ),
    (
        "fluent_bit/hash_table_publication.qv",
        include_str!("../contracts/fluent_bit/hash_table_publication.qv"),
    ),
    (
        "fluent_bit/http_server/api/v1/health.qv",
        include_str!("../contracts/fluent_bit/http_server/api/v1/health.qv"),
    ),
    (
        "fluent_bit/http_server/api/v1/uptime.qv",
        include_str!("../contracts/fluent_bit/http_server/api/v1/uptime.qv"),
    ),
    (
        "fluent_bit/http_server/api/v2/reload.qv",
        include_str!("../contracts/fluent_bit/http_server/api/v2/reload.qv"),
    ),
    (
        "fluent_bit/http_server/flb_hs.qv",
        include_str!("../contracts/fluent_bit/http_server/flb_hs.qv"),
    ),
    (
        "fluent_bit/http_server/flb_hs_endpoints.qv",
        include_str!("../contracts/fluent_bit/http_server/flb_hs_endpoints.qv"),
    ),
    (
        "fluent_bit/http_server/flb_hs_utils.qv",
        include_str!("../contracts/fluent_bit/http_server/flb_hs_utils.qv"),
    ),
    (
        "fluent_bit/http_server/flb_http_server.qv",
        include_str!("../contracts/fluent_bit/http_server/flb_http_server.qv"),
    ),
    (
        "fluent_bit/http_server/flb_http_server_config_map.qv",
        include_str!("../contracts/fluent_bit/http_server/flb_http_server_config_map.qv"),
    ),
    (
        "fluent_bit/http_server/flb_http_server_http1.qv",
        include_str!("../contracts/fluent_bit/http_server/flb_http_server_http1.qv"),
    ),
    (
        "fluent_bit/http_server/flb_http_server_http2.qv",
        include_str!("../contracts/fluent_bit/http_server/flb_http_server_http2.qv"),
    ),
    (
        "fluent_bit/http_upstream_slist.qv",
        include_str!("../contracts/fluent_bit/http_upstream_slist.qv"),
    ),
    (
        "fluent_bit/input_chunk_destroy.qv",
        include_str!("../contracts/fluent_bit/input_chunk_destroy.qv"),
    ),
    (
        "fluent_bit/input_chunk_destroy_direct_routes.qv",
        include_str!("../contracts/fluent_bit/input_chunk_destroy_direct_routes.qv"),
    ),
    (
        "fluent_bit/input_chunk_helpers.qv",
        include_str!("../contracts/fluent_bit/input_chunk_helpers.qv"),
    ),
    (
        "fluent_bit/input_chunk_is_up.qv",
        include_str!("../contracts/fluent_bit/input_chunk_is_up.qv"),
    ),
    (
        "fluent_bit/input_chunk_name.qv",
        include_str!("../contracts/fluent_bit/input_chunk_name.qv"),
    ),
    (
        "fluent_bit/input_chunk_sizes.qv",
        include_str!("../contracts/fluent_bit/input_chunk_sizes.qv"),
    ),
    (
        "fluent_bit/input_chunk_total_size.qv",
        include_str!("../contracts/fluent_bit/input_chunk_total_size.qv"),
    ),
    (
        "fluent_bit/input_collector_registration.qv",
        include_str!("../contracts/fluent_bit/input_collector_registration.qv"),
    ),
    (
        "fluent_bit/input_instance.qv",
        include_str!("../contracts/fluent_bit/input_instance.qv"),
    ),
    (
        "fluent_bit/instance_registry.qv",
        include_str!("../contracts/fluent_bit/instance_registry.qv"),
    ),
    (
        "fluent_bit/json_mut.qv",
        include_str!("../contracts/fluent_bit/json_mut.qv"),
    ),
    (
        "fluent_bit/lib_engine_thread.qv",
        include_str!("../contracts/fluent_bit/lib_engine_thread.qv"),
    ),
    (
        "fluent_bit/log_event_encoder.qv",
        include_str!("../contracts/fluent_bit/log_event_encoder.qv"),
    ),
    (
        "fluent_bit/logging.qv",
        include_str!("../contracts/fluent_bit/logging.qv"),
    ),
    (
        "fluent_bit/loop_owner.qv",
        include_str!("../contracts/fluent_bit/loop_owner.qv"),
    ),
    (
        "fluent_bit/memory.qv",
        include_str!("../contracts/fluent_bit/memory.qv"),
    ),
    (
        "fluent_bit/multiline/flb_ml.qv",
        include_str!("../contracts/fluent_bit/multiline/flb_ml.qv"),
    ),
    (
        "fluent_bit/multiline/flb_ml_group.qv",
        include_str!("../contracts/fluent_bit/multiline/flb_ml_group.qv"),
    ),
    (
        "fluent_bit/multiline/flb_ml_mode.qv",
        include_str!("../contracts/fluent_bit/multiline/flb_ml_mode.qv"),
    ),
    (
        "fluent_bit/multiline/flb_ml_parser.qv",
        include_str!("../contracts/fluent_bit/multiline/flb_ml_parser.qv"),
    ),
    (
        "fluent_bit/multiline/flb_ml_parser_cri.qv",
        include_str!("../contracts/fluent_bit/multiline/flb_ml_parser_cri.qv"),
    ),
    (
        "fluent_bit/multiline/flb_ml_parser_docker.qv",
        include_str!("../contracts/fluent_bit/multiline/flb_ml_parser_docker.qv"),
    ),
    (
        "fluent_bit/multiline/flb_ml_rule.qv",
        include_str!("../contracts/fluent_bit/multiline/flb_ml_rule.qv"),
    ),
    (
        "fluent_bit/multiline/flb_ml_stream.qv",
        include_str!("../contracts/fluent_bit/multiline/flb_ml_stream.qv"),
    ),
    (
        "fluent_bit/null_deref.qv",
        include_str!("../contracts/fluent_bit/null_deref.qv"),
    ),
    (
        "fluent_bit/opentelemetry/flb_opentelemetry_logs_json.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/flb_opentelemetry_logs_json.qv"),
    ),
    (
        "fluent_bit/opentelemetry/flb_opentelemetry_logs_proto.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/flb_opentelemetry_logs_proto.qv"),
    ),
    (
        "fluent_bit/opentelemetry/flb_opentelemetry_metrics.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/flb_opentelemetry_metrics.qv"),
    ),
    (
        "fluent_bit/opentelemetry/flb_opentelemetry_otlp_json.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/flb_opentelemetry_otlp_json.qv"),
    ),
    (
        "fluent_bit/opentelemetry/flb_opentelemetry_otlp_proto.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/flb_opentelemetry_otlp_proto.qv"),
    ),
    (
        "fluent_bit/opentelemetry/flb_opentelemetry_protobuf.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/flb_opentelemetry_protobuf.qv"),
    ),
    (
        "fluent_bit/opentelemetry/flb_opentelemetry_traces.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/flb_opentelemetry_traces.qv"),
    ),
    (
        "fluent_bit/opentelemetry/flb_opentelemetry_utils.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/flb_opentelemetry_utils.qv"),
    ),
    (
        "fluent_bit/outer.qv",
        include_str!("../contracts/fluent_bit/outer.qv"),
    ),
    (
        "fluent_bit/output_flush_id.qv",
        include_str!("../contracts/fluent_bit/output_flush_id.qv"),
    ),
    (
        "fluent_bit/output_singleplex.qv",
        include_str!("../contracts/fluent_bit/output_singleplex.qv"),
    ),
    (
        "fluent_bit/overlap_projections.qv",
        include_str!("../contracts/fluent_bit/overlap_projections.qv"),
    ),
    (
        "fluent_bit/pipe_event_channel.qv",
        include_str!("../contracts/fluent_bit/pipe_event_channel.qv"),
    ),
    (
        "fluent_bit/plugins/custom_calyptia/calyptia.qv",
        include_str!("../contracts/fluent_bit/plugins/custom_calyptia/calyptia.qv"),
    ),
    (
        "fluent_bit/plugins/filter_alter_size/alter_size.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_alter_size/alter_size.qv"),
    ),
    (
        "fluent_bit/plugins/filter_aws/aws.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_aws/aws.qv"),
    ),
    (
        "fluent_bit/plugins/filter_checklist/checklist.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_checklist/checklist.qv"),
    ),
    (
        "fluent_bit/plugins/filter_ecs/ecs.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_ecs/ecs.qv"),
    ),
    (
        "fluent_bit/plugins/filter_expect/expect.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_expect/expect.qv"),
    ),
    (
        "fluent_bit/plugins/filter_geoip2/geoip2.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_geoip2/geoip2.qv"),
    ),
    (
        "fluent_bit/plugins/filter_grep/grep.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_grep/grep.qv"),
    ),
    (
        "fluent_bit/plugins/filter_kubernetes/kube_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_kubernetes/kube_conf.qv"),
    ),
    (
        "fluent_bit/plugins/filter_kubernetes/kube_meta.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_kubernetes/kube_meta.qv"),
    ),
    (
        "fluent_bit/plugins/filter_kubernetes/kube_property.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_kubernetes/kube_property.qv"),
    ),
    (
        "fluent_bit/plugins/filter_kubernetes/kube_regex.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_kubernetes/kube_regex.qv"),
    ),
    (
        "fluent_bit/plugins/filter_log_to_metrics/log_to_metrics.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_log_to_metrics/log_to_metrics.qv"),
    ),
    (
        "fluent_bit/plugins/filter_lua/lua_config.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_lua/lua_config.qv"),
    ),
    (
        "fluent_bit/plugins/filter_modify/modify.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_modify/modify.qv"),
    ),
    (
        "fluent_bit/plugins/filter_multiline/ml.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_multiline/ml.qv"),
    ),
    (
        "fluent_bit/plugins/filter_multiline/ml_concat.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_multiline/ml_concat.qv"),
    ),
    (
        "fluent_bit/plugins/filter_nest/nest.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_nest/nest.qv"),
    ),
    (
        "fluent_bit/plugins/filter_parser/filter_parser.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_parser/filter_parser.qv"),
    ),
    (
        "fluent_bit/plugins/filter_record_modifier/filter_modifier.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_record_modifier/filter_modifier.qv"),
    ),
    (
        "fluent_bit/plugins/filter_rewrite_tag/rewrite_tag.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_rewrite_tag/rewrite_tag.qv"),
    ),
    (
        "fluent_bit/plugins/filter_stdout/stdout.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_stdout/stdout.qv"),
    ),
    (
        "fluent_bit/plugins/filter_sysinfo/sysinfo_platform.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_sysinfo/sysinfo_platform.qv"),
    ),
    (
        "fluent_bit/plugins/filter_throttle/window.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_throttle/window.qv"),
    ),
    (
        "fluent_bit/plugins/filter_throttle_size/size_window.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_throttle_size/size_window.qv"),
    ),
    (
        "fluent_bit/plugins/filter_type_converter/type_converter.qv",
        include_str!("../contracts/fluent_bit/plugins/filter_type_converter/type_converter.qv"),
    ),
    (
        "fluent_bit/plugins/in_blob/blob.qv",
        include_str!("../contracts/fluent_bit/plugins/in_blob/blob.qv"),
    ),
    (
        "fluent_bit/plugins/in_blob/blob_db.qv",
        include_str!("../contracts/fluent_bit/plugins/in_blob/blob_db.qv"),
    ),
    (
        "fluent_bit/plugins/in_blob/blob_file.qv",
        include_str!("../contracts/fluent_bit/plugins/in_blob/blob_file.qv"),
    ),
    (
        "fluent_bit/plugins/in_calyptia_fleet/in_calyptia_fleet.qv",
        include_str!("../contracts/fluent_bit/plugins/in_calyptia_fleet/in_calyptia_fleet.qv"),
    ),
    (
        "fluent_bit/plugins/in_collectd/typesdb.qv",
        include_str!("../contracts/fluent_bit/plugins/in_collectd/typesdb.qv"),
    ),
    (
        "fluent_bit/plugins/in_cpu/cpu.qv",
        include_str!("../contracts/fluent_bit/plugins/in_cpu/cpu.qv"),
    ),
    (
        "fluent_bit/plugins/in_disk/in_disk.qv",
        include_str!("../contracts/fluent_bit/plugins/in_disk/in_disk.qv"),
    ),
    (
        "fluent_bit/plugins/in_docker/cgroup_v1.qv",
        include_str!("../contracts/fluent_bit/plugins/in_docker/cgroup_v1.qv"),
    ),
    (
        "fluent_bit/plugins/in_docker/cgroup_v2.qv",
        include_str!("../contracts/fluent_bit/plugins/in_docker/cgroup_v2.qv"),
    ),
    (
        "fluent_bit/plugins/in_docker/docker.qv",
        include_str!("../contracts/fluent_bit/plugins/in_docker/docker.qv"),
    ),
    (
        "fluent_bit/plugins/in_docker_events/docker_events.qv",
        include_str!("../contracts/fluent_bit/plugins/in_docker_events/docker_events.qv"),
    ),
    (
        "fluent_bit/plugins/in_docker_events/docker_events_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_docker_events/docker_events_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_dummy/in_dummy.qv",
        include_str!("../contracts/fluent_bit/plugins/in_dummy/in_dummy.qv"),
    ),
    (
        "fluent_bit/plugins/in_ebpf/in_ebpf.qv",
        include_str!("../contracts/fluent_bit/plugins/in_ebpf/in_ebpf.qv"),
    ),
    (
        "fluent_bit/plugins/in_elasticsearch.qv",
        include_str!("../contracts/fluent_bit/plugins/in_elasticsearch.qv"),
    ),
    (
        "fluent_bit/plugins/in_elasticsearch/in_elasticsearch_bulk_prot.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/in_elasticsearch/in_elasticsearch_bulk_prot.qv"
        ),
    ),
    (
        "fluent_bit/plugins/in_emitter/emitter.qv",
        include_str!("../contracts/fluent_bit/plugins/in_emitter/emitter.qv"),
    ),
    (
        "fluent_bit/plugins/in_event_test/event_test.qv",
        include_str!("../contracts/fluent_bit/plugins/in_event_test/event_test.qv"),
    ),
    (
        "fluent_bit/plugins/in_event_type/event_type.qv",
        include_str!("../contracts/fluent_bit/plugins/in_event_type/event_type.qv"),
    ),
    (
        "fluent_bit/plugins/in_exec/in_exec.qv",
        include_str!("../contracts/fluent_bit/plugins/in_exec/in_exec.qv"),
    ),
    (
        "fluent_bit/plugins/in_fluentbit_metrics/metrics.qv",
        include_str!("../contracts/fluent_bit/plugins/in_fluentbit_metrics/metrics.qv"),
    ),
    (
        "fluent_bit/plugins/in_forward/fw_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_forward/fw_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_forward/fw_conn.qv",
        include_str!("../contracts/fluent_bit/plugins/in_forward/fw_conn.qv"),
    ),
    (
        "fluent_bit/plugins/in_head/in_head.qv",
        include_str!("../contracts/fluent_bit/plugins/in_head/in_head.qv"),
    ),
    (
        "fluent_bit/plugins/in_health/health.qv",
        include_str!("../contracts/fluent_bit/plugins/in_health/health.qv"),
    ),
    (
        "fluent_bit/plugins/in_http/http_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_http/http_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_kmsg/in_kmsg.qv",
        include_str!("../contracts/fluent_bit/plugins/in_kmsg/in_kmsg.qv"),
    ),
    (
        "fluent_bit/plugins/in_kubernetes_events/kubernetes_events_conf.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/in_kubernetes_events/kubernetes_events_conf.qv"
        ),
    ),
    (
        "fluent_bit/plugins/in_mem/proc.qv",
        include_str!("../contracts/fluent_bit/plugins/in_mem/proc.qv"),
    ),
    (
        "fluent_bit/plugins/in_mqtt/mqtt_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_mqtt/mqtt_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_mqtt/mqtt_conn.qv",
        include_str!("../contracts/fluent_bit/plugins/in_mqtt/mqtt_conn.qv"),
    ),
    (
        "fluent_bit/plugins/in_netif/in_netif.qv",
        include_str!("../contracts/fluent_bit/plugins/in_netif/in_netif.qv"),
    ),
    (
        "fluent_bit/plugins/in_nginx_exporter_metrics/nginx.qv",
        include_str!("../contracts/fluent_bit/plugins/in_nginx_exporter_metrics/nginx.qv"),
    ),
    (
        "fluent_bit/plugins/in_node_exporter_metrics/ne_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_node_exporter_metrics/ne_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_opentelemetry/opentelemetry_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_opentelemetry/opentelemetry_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_opentelemetry/opentelemetry_logs.qv",
        include_str!("../contracts/fluent_bit/plugins/in_opentelemetry/opentelemetry_logs.qv"),
    ),
    (
        "fluent_bit/plugins/in_opentelemetry/opentelemetry_utils.qv",
        include_str!("../contracts/fluent_bit/plugins/in_opentelemetry/opentelemetry_utils.qv"),
    ),
    (
        "fluent_bit/plugins/in_podman_metrics/podman_metrics_data.qv",
        include_str!("../contracts/fluent_bit/plugins/in_podman_metrics/podman_metrics_data.qv"),
    ),
    (
        "fluent_bit/plugins/in_proc/in_proc.qv",
        include_str!("../contracts/fluent_bit/plugins/in_proc/in_proc.qv"),
    ),
    (
        "fluent_bit/plugins/in_prometheus_remote_write/prom_rw_config.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/in_prometheus_remote_write/prom_rw_config.qv"
        ),
    ),
    (
        "fluent_bit/plugins/in_random/random.qv",
        include_str!("../contracts/fluent_bit/plugins/in_random/random.qv"),
    ),
    (
        "fluent_bit/plugins/in_serial/in_serial_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_serial/in_serial_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_splunk/splunk_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_splunk/splunk_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_stdin/in_stdin.qv",
        include_str!("../contracts/fluent_bit/plugins/in_stdin/in_stdin.qv"),
    ),
    (
        "fluent_bit/plugins/in_storage_backlog/sb.qv",
        include_str!("../contracts/fluent_bit/plugins/in_storage_backlog/sb.qv"),
    ),
    (
        "fluent_bit/plugins/in_syslog/syslog_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/in_syslog/syslog_conf.qv"),
    ),
    (
        "fluent_bit/plugins/in_syslog/syslog_conn.qv",
        include_str!("../contracts/fluent_bit/plugins/in_syslog/syslog_conn.qv"),
    ),
    (
        "fluent_bit/plugins/in_syslog/syslog_server.qv",
        include_str!("../contracts/fluent_bit/plugins/in_syslog/syslog_server.qv"),
    ),
    (
        "fluent_bit/plugins/in_systemd/systemd_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_systemd/systemd_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_systemd/systemd_db.qv",
        include_str!("../contracts/fluent_bit/plugins/in_systemd/systemd_db.qv"),
    ),
    (
        "fluent_bit/plugins/in_tail/tail_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_tail/tail_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_tail/tail_db.qv",
        include_str!("../contracts/fluent_bit/plugins/in_tail/tail_db.qv"),
    ),
    (
        "fluent_bit/plugins/in_tail/tail_dockermode.qv",
        include_str!("../contracts/fluent_bit/plugins/in_tail/tail_dockermode.qv"),
    ),
    (
        "fluent_bit/plugins/in_tail/tail_file.qv",
        include_str!("../contracts/fluent_bit/plugins/in_tail/tail_file.qv"),
    ),
    (
        "fluent_bit/plugins/in_tail/tail_multiline.qv",
        include_str!("../contracts/fluent_bit/plugins/in_tail/tail_multiline.qv"),
    ),
    (
        "fluent_bit/plugins/in_tail/tail_scan.qv",
        include_str!("../contracts/fluent_bit/plugins/in_tail/tail_scan.qv"),
    ),
    (
        "fluent_bit/plugins/in_tcp/tcp_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_tcp/tcp_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_thermal/in_thermal.qv",
        include_str!("../contracts/fluent_bit/plugins/in_thermal/in_thermal.qv"),
    ),
    (
        "fluent_bit/plugins/in_udp/udp_config.qv",
        include_str!("../contracts/fluent_bit/plugins/in_udp/udp_config.qv"),
    ),
    (
        "fluent_bit/plugins/in_udp/udp_conn.qv",
        include_str!("../contracts/fluent_bit/plugins/in_udp/udp_conn.qv"),
    ),
    (
        "fluent_bit/plugins/out_azure/azure_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_azure/azure_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_azure_blob/azure_blob_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_azure_blob/azure_blob_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_azure_kusto/azure_kusto_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_azure_kusto/azure_kusto_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_azure_logs_ingestion/azure_logs_ingestion_conf.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/out_azure_logs_ingestion/azure_logs_ingestion_conf.qv"
        ),
    ),
    (
        "fluent_bit/plugins/out_bigquery/bigquery_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_bigquery/bigquery_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_chronicle/chronicle_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_chronicle/chronicle_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_cloudwatch_logs/cloudwatch_api.qv",
        include_str!("../contracts/fluent_bit/plugins/out_cloudwatch_logs/cloudwatch_api.qv"),
    ),
    (
        "fluent_bit/plugins/out_cloudwatch_logs/cloudwatch_logs.qv",
        include_str!("../contracts/fluent_bit/plugins/out_cloudwatch_logs/cloudwatch_logs.qv"),
    ),
    (
        "fluent_bit/plugins/out_datadog/datadog_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_datadog/datadog_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_es.qv",
        include_str!("../contracts/fluent_bit/plugins/out_es.qv"),
    ),
    (
        "fluent_bit/plugins/out_es/es_bulk.qv",
        include_str!("../contracts/fluent_bit/plugins/out_es/es_bulk.qv"),
    ),
    (
        "fluent_bit/plugins/out_es/es_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_es/es_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_file/file_rotate.qv",
        include_str!("../contracts/fluent_bit/plugins/out_file/file_rotate.qv"),
    ),
    (
        "fluent_bit/plugins/out_forward/forward.qv",
        include_str!("../contracts/fluent_bit/plugins/out_forward/forward.qv"),
    ),
    (
        "fluent_bit/plugins/out_forward/forward_format.qv",
        include_str!("../contracts/fluent_bit/plugins/out_forward/forward_format.qv"),
    ),
    (
        "fluent_bit/plugins/out_gcs/gcs.qv",
        include_str!("../contracts/fluent_bit/plugins/out_gcs/gcs.qv"),
    ),
    (
        "fluent_bit/plugins/out_http/http_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_http/http_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_influxdb/influxdb_bulk.qv",
        include_str!("../contracts/fluent_bit/plugins/out_influxdb/influxdb_bulk.qv"),
    ),
    (
        "fluent_bit/plugins/out_kafka/kafka.qv",
        include_str!("../contracts/fluent_bit/plugins/out_kafka/kafka.qv"),
    ),
    (
        "fluent_bit/plugins/out_kafka/kafka_config.qv",
        include_str!("../contracts/fluent_bit/plugins/out_kafka/kafka_config.qv"),
    ),
    (
        "fluent_bit/plugins/out_kafka/kafka_topic.qv",
        include_str!("../contracts/fluent_bit/plugins/out_kafka/kafka_topic.qv"),
    ),
    (
        "fluent_bit/plugins/out_kinesis_firehose/firehose.qv",
        include_str!("../contracts/fluent_bit/plugins/out_kinesis_firehose/firehose.qv"),
    ),
    (
        "fluent_bit/plugins/out_kinesis_firehose/firehose_api.qv",
        include_str!("../contracts/fluent_bit/plugins/out_kinesis_firehose/firehose_api.qv"),
    ),
    (
        "fluent_bit/plugins/out_kinesis_streams/kinesis.qv",
        include_str!("../contracts/fluent_bit/plugins/out_kinesis_streams/kinesis.qv"),
    ),
    (
        "fluent_bit/plugins/out_kinesis_streams/kinesis_api.qv",
        include_str!("../contracts/fluent_bit/plugins/out_kinesis_streams/kinesis_api.qv"),
    ),
    (
        "fluent_bit/plugins/out_loki/loki.qv",
        include_str!("../contracts/fluent_bit/plugins/out_loki/loki.qv"),
    ),
    (
        "fluent_bit/plugins/out_nats/nats.qv",
        include_str!("../contracts/fluent_bit/plugins/out_nats/nats.qv"),
    ),
    (
        "fluent_bit/plugins/out_opensearch/os_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_opensearch/os_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_opentelemetry/opentelemetry_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_opentelemetry/opentelemetry_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_opentelemetry/opentelemetry_logs.qv",
        include_str!("../contracts/fluent_bit/plugins/out_opentelemetry/opentelemetry_logs.qv"),
    ),
    (
        "fluent_bit/plugins/out_opentelemetry/opentelemetry_utils.qv",
        include_str!("../contracts/fluent_bit/plugins/out_opentelemetry/opentelemetry_utils.qv"),
    ),
    (
        "fluent_bit/plugins/out_oracle_log_analytics/oci_logan_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_oracle_log_analytics/oci_logan_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_pgsql/pgsql_connections.qv",
        include_str!("../contracts/fluent_bit/plugins/out_pgsql/pgsql_connections.qv"),
    ),
    (
        "fluent_bit/plugins/out_prometheus_exporter/prom_http.qv",
        include_str!("../contracts/fluent_bit/plugins/out_prometheus_exporter/prom_http.qv"),
    ),
    (
        "fluent_bit/plugins/out_prometheus_remote_write/remote_write_conf.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/out_prometheus_remote_write/remote_write_conf.qv"
        ),
    ),
    (
        "fluent_bit/plugins/out_s3/s3.qv",
        include_str!("../contracts/fluent_bit/plugins/out_s3/s3.qv"),
    ),
    (
        "fluent_bit/plugins/out_s3/s3_multipart.qv",
        include_str!("../contracts/fluent_bit/plugins/out_s3/s3_multipart.qv"),
    ),
    (
        "fluent_bit/plugins/out_s3/s3_store.qv",
        include_str!("../contracts/fluent_bit/plugins/out_s3/s3_store.qv"),
    ),
    (
        "fluent_bit/plugins/out_s3/s3_uploader.qv",
        include_str!("../contracts/fluent_bit/plugins/out_s3/s3_uploader.qv"),
    ),
    (
        "fluent_bit/plugins/out_splunk/splunk_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_splunk/splunk_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_stackdriver/stackdriver_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_stackdriver/stackdriver_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_syslog/syslog_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_syslog/syslog_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_tcp/tcp_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_tcp/tcp_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_td/td_config.qv",
        include_str!("../contracts/fluent_bit/plugins/out_td/td_config.qv"),
    ),
    (
        "fluent_bit/plugins/out_udp/udp_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_udp/udp_conf.qv"),
    ),
    (
        "fluent_bit/plugins/out_vivo_exporter/vivo_http.qv",
        include_str!("../contracts/fluent_bit/plugins/out_vivo_exporter/vivo_http.qv"),
    ),
    (
        "fluent_bit/plugins/out_websocket/websocket_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/out_websocket/websocket_conf.qv"),
    ),
    (
        "fluent_bit/plugins/processor_content_modifier/cm_config.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_content_modifier/cm_config.qv"),
    ),
    (
        "fluent_bit/plugins/processor_content_modifier/cm_metrics.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_content_modifier/cm_metrics.qv"),
    ),
    (
        "fluent_bit/plugins/processor_content_modifier/cm_opentelemetry.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_content_modifier/cm_opentelemetry.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_content_modifier/cm_traces.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_content_modifier/cm_traces.qv"),
    ),
    (
        "fluent_bit/plugins/processor_content_modifier/cm_utils.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_content_modifier/cm_utils.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts/fts_proto.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts/fts_proto.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts/fts_recipe.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts/fts_recipe.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts/fts_runtime.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts/fts_runtime.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts/fts_snapshot_window.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts/fts_snapshot_window.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts/fts_state.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts/fts_state.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts/fts_values.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts/fts_values.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts/fts_window.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts/fts_window.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts/fts_window_runtime.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts/fts_window_runtime.qv"),
    ),
    (
        "fluent_bit/plugins/processor_labels/labels.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_labels/labels.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_cond_attribute.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_sampling/sampling_cond_attribute.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_cond_boolean_attribute.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_sampling/sampling_cond_boolean_attribute.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_cond_latency.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sampling/sampling_cond_latency.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_cond_numeric_attribute.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_sampling/sampling_cond_numeric_attribute.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_cond_span_count.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_sampling/sampling_cond_span_count.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_cond_status_codes.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_sampling/sampling_cond_status_codes.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_cond_string_attribute.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_sampling/sampling_cond_string_attribute.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_cond_trace_state.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_sampling/sampling_cond_trace_state.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_conditions.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sampling/sampling_conditions.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_conf.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sampling/sampling_conf.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sampling/sampling_span_registry.qv",
        include_str!(
            "../contracts/fluent_bit/plugins/processor_sampling/sampling_span_registry.qv"
        ),
    ),
    (
        "fluent_bit/plugins/processor_sql/parser/sql_expression.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sql/parser/sql_expression.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sql/parser/sql_parser.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sql/parser/sql_parser.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sql/sql.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sql/sql.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sql/sql_config.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sql/sql_config.qv"),
    ),
    (
        "fluent_bit/plugins/processor_tda/tda.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_tda/tda.qv"),
    ),
    (
        "fluent_bit/plugins/win32/in_winevtlog.qv",
        include_str!("../contracts/fluent_bit/plugins/win32/in_winevtlog.qv"),
    ),
    (
        "fluent_bit/proxy/go/go.qv",
        include_str!("../contracts/fluent_bit/proxy/go/go.qv"),
    ),
    (
        "fluent_bit/record_accessor/cf_ra_cond_ext.qv",
        include_str!("../contracts/fluent_bit/record_accessor/cf_ra_cond_ext.qv"),
    ),
    (
        "fluent_bit/record_accessor/flb_ra_lex.qv",
        include_str!("../contracts/fluent_bit/record_accessor/flb_ra_lex.qv"),
    ),
    (
        "fluent_bit/record_accessor/flb_ra_parser.qv",
        include_str!("../contracts/fluent_bit/record_accessor/flb_ra_parser.qv"),
    ),
    (
        "fluent_bit/resource_busy_state.qv",
        include_str!("../contracts/fluent_bit/resource_busy_state.qv"),
    ),
    (
        "fluent_bit/resource_memory.qv",
        include_str!("../contracts/fluent_bit/resource_memory.qv"),
    ),
    (
        "fluent_bit/resource_string.qv",
        include_str!("../contracts/fluent_bit/resource_string.qv"),
    ),
    (
        "fluent_bit/result_range.qv",
        include_str!("../contracts/fluent_bit/result_range.qv"),
    ),
    (
        "fluent_bit/retry_lifecycle.qv",
        include_str!("../contracts/fluent_bit/retry_lifecycle.qv"),
    ),
    (
        "fluent_bit/routes_mask.qv",
        include_str!("../contracts/fluent_bit/routes_mask.qv"),
    ),
    (
        "fluent_bit/scalar_helpers.qv",
        include_str!("../contracts/fluent_bit/scalar_helpers.qv"),
    ),
    (
        "fluent_bit/sds_lifetime.qv",
        include_str!("../contracts/fluent_bit/sds_lifetime.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp_aggregate_func.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp_aggregate_func.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp_func_record.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp_func_record.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp_func_time.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp_func_time.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp_groupby.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp_groupby.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp_key.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp_key.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp_snapshot.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp_snapshot.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp_stream.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp_stream.qv"),
    ),
    (
        "fluent_bit/stream_processor/flb_sp_window.qv",
        include_str!("../contracts/fluent_bit/stream_processor/flb_sp_window.qv"),
    ),
    (
        "fluent_bit/stream_processor/parser/flb_sp_lex.qv",
        include_str!("../contracts/fluent_bit/stream_processor/parser/flb_sp_lex.qv"),
    ),
    (
        "fluent_bit/stream_processor/parser/flb_sp_parser.qv",
        include_str!("../contracts/fluent_bit/stream_processor/parser/flb_sp_parser.qv"),
    ),
    (
        "fluent_bit/stream_processor/parser/sp.qv",
        include_str!("../contracts/fluent_bit/stream_processor/parser/sp.qv"),
    ),
    (
        "fluent_bit/stream_processor/sp.qv",
        include_str!("../contracts/fluent_bit/stream_processor/sp.qv"),
    ),
    (
        "fluent_bit/task_route_queries.qv",
        include_str!("../contracts/fluent_bit/task_route_queries.qv"),
    ),
    (
        "fluent_bit/task_users.qv",
        include_str!("../contracts/fluent_bit/task_users.qv"),
    ),
    (
        "fluent_bit/teardown_destroy.qv",
        include_str!("../contracts/fluent_bit/teardown_destroy.qv"),
    ),
    (
        "fluent_bit/third_party/cmt_encode_opentelemetry.qv",
        include_str!("../contracts/fluent_bit/third_party/cmt_encode_opentelemetry.qv"),
    ),
    (
        "fluent_bit/third_party/ctr_encode_opentelemetry.qv",
        include_str!("../contracts/fluent_bit/third_party/ctr_encode_opentelemetry.qv"),
    ),
    (
        "fluent_bit/third_party/jsmn.qv",
        include_str!("../contracts/fluent_bit/third_party/jsmn.qv"),
    ),
    (
        "fluent_bit/third_party/mk_utils.qv",
        include_str!("../contracts/fluent_bit/third_party/mk_utils.qv"),
    ),
    (
        "fluent_bit/third_party/nghttp2_callbacks.qv",
        include_str!("../contracts/fluent_bit/third_party/nghttp2_callbacks.qv"),
    ),
    (
        "fluent_bit/third_party/nghttp2_session.qv",
        include_str!("../contracts/fluent_bit/third_party/nghttp2_session.qv"),
    ),
    (
        "fluent_bit/third_party/snappy.qv",
        include_str!("../contracts/fluent_bit/third_party/snappy.qv"),
    ),
    (
        "fluent_bit/third_party/tls_openssl.qv",
        include_str!("../contracts/fluent_bit/third_party/tls_openssl.qv"),
    ),
    (
        "fluent_bit/third_party/zstd_decompress.qv",
        include_str!("../contracts/fluent_bit/third_party/zstd_decompress.qv"),
    ),
    (
        "fluent_bit/time.qv",
        include_str!("../contracts/fluent_bit/time.qv"),
    ),
    (
        "fluent_bit/tls/flb_tls.qv",
        include_str!("../contracts/fluent_bit/tls/flb_tls.qv"),
    ),
    (
        "fluent_bit/tls/openssl.qv",
        include_str!("../contracts/fluent_bit/tls/openssl.qv"),
    ),
    (
        "fluent_bit/tls/sched_proxy_hs.qv",
        include_str!("../contracts/fluent_bit/tls/sched_proxy_hs.qv"),
    ),
    (
        "fluent_bit/unicode/flb_conv.qv",
        include_str!("../contracts/fluent_bit/unicode/flb_conv.qv"),
    ),
    (
        "fluent_bit/unicode/flb_wchar.qv",
        include_str!("../contracts/fluent_bit/unicode/flb_wchar.qv"),
    ),
    (
        "fluent_bit/unicode/unicode_file_fstore_ha.qv",
        include_str!("../contracts/fluent_bit/unicode/unicode_file_fstore_ha.qv"),
    ),
    (
        "fluent_bit/wasm.qv",
        include_str!("../contracts/fluent_bit/wasm.qv"),
    ),
    (
        "fluent_bit/wasm/flb_wasm.qv",
        include_str!("../contracts/fluent_bit/wasm/flb_wasm.qv"),
    ),
    (
        "fluent_bit/win32_net_pipe.qv",
        include_str!("../contracts/fluent_bit/win32_net_pipe.qv"),
    ),
];

/// The source text of one owned module, by logical path.
pub fn contract(path: &str) -> Option<&'static str> {
    CONTRACTS
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(_, text)| *text)
}

/// Construct a semigroup-composable audit result attributed to this provider.
#[must_use]
pub fn audit_result(
    verdict: quirin_provider_plugin::semigroup::Verdict,
) -> quirin_provider_plugin::semigroup::ProviderAuditResult {
    quirin_provider_plugin::semigroup::ProviderAuditResult::new(env!("CARGO_PKG_NAME"), verdict)
}

#[cfg(test)]
#[path = "../../../tests/support/tracked_files.rs"]
mod tracked_files;

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `requires resource_premise(NAME, STATEMENT)` clause of a module,
    /// comments removed, as `(NAME, STATEMENT)` with the statement trimmed.
    /// `resource_premise_all(` and the other `resource_premise_*` heads are
    /// different clauses and are not read.
    fn premise_clauses(module: &str) -> Vec<(String, String)> {
        let text = module
            .lines()
            .map(|line| line.split("//").next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n");
        let mut out = Vec::new();
        let mut rest = text.as_str();
        while let Some(at) = rest.find("requires resource_premise(") {
            let clause = &rest[at + "requires resource_premise(".len()..];
            let end = clause.find(';').expect("a premise clause ends with `;`");
            let (name, statement) = clause[..end]
                .trim_end()
                .strip_suffix(')')
                .and_then(|arguments| arguments.split_once(','))
                .expect("a premise clause has a name and a statement");
            out.push((name.trim().to_owned(), statement.trim().to_owned()));
            rest = &clause[end..];
        }
        out
    }

    /// Card SP3-SYMBOLIC-FLUENT-BIT-LIBC-PREMISES (contract specification
    /// C04.18.9; user decision 2026-11-20): a premise of this crate is a
    /// formula, never a sentence. The crate has no checker binary, so its own
    /// test refuses a statement written as a string literal, in every module.
    /// It states exactly three premises, each once.
    #[test]
    fn every_premise_is_a_formula() {
        let mut names = Vec::new();
        for (path, text) in CONTRACTS {
            for (name, statement) in premise_clauses(text) {
                assert!(
                    !statement.starts_with('"'),
                    "{path}: `{name}` states its premise in prose; a premise of this crate is \
                     a formula (C04.18.9)"
                );
                names.push(name);
            }
        }
        names.sort();
        assert_eq!(
            names,
            [
                "ingestion_active",
                "synchronous_output_reachability",
                "untracked_handback"
            ]
        );
        // The reader of this test refuses the prose form.
        let prose = "contract {\n    requires resource_premise(p, \"a sentence\");\n};";
        assert_eq!(
            premise_clauses(prose),
            [("p".to_owned(), "\"a sentence\"".to_owned())]
        );
        assert!(premise_clauses("requires resource_premise_all(p, a, b);").is_empty());
    }

    /// Card CONTRACT-INHERIT-ADOPTION: the recorded namespace is the one the
    /// load path derives from the package name, and every published module
    /// is an owned one, listed once, in order.
    #[test]
    fn namespace_is_derived_and_published_modules_are_owned() {
        let derived = env!("CARGO_PKG_NAME")
            .strip_prefix("quirin-provider-")
            .expect("a contract crate is named quirin-provider-NAME")
            .replace('-', "_");
        assert_eq!(NAMESPACE, derived);
        assert!(PUBLISHED.windows(2).all(|pair| pair[0] < pair[1]));
        for module in PUBLISHED {
            assert!(CONTRACTS.iter().any(|(name, _)| name == module), "{module}");
        }
    }

    /// Card CONTRACT-INHERIT-ADOPTION: every `#include` this crate's contracts
    /// write names a module the libc crate publishes (the load path would
    /// refuse anything else with `QI004`/`QI005`), through the declared Cargo
    /// edge this test links, so the edge is load-bearing and not decorative.
    /// Card R131-INSTANCE-CONSTRUCTORS (USER DECISION 2026-12-07, option A):
    /// a same-crate include is admitted too, under the same publication gate
    /// (C15: it must name one of this crate's own [`PUBLISHED`] modules, never
    /// itself); any other crate is still refused, and at least one libc
    /// include must remain.
    #[test]
    fn every_include_names_a_published_libc_module() {
        let mut includes = 0;
        for (name, text) in CONTRACTS {
            for line in text.lines() {
                let line = line.split("//").next().unwrap().trim();
                if !line.starts_with('#') {
                    continue;
                }
                let target = line
                    .strip_prefix("#include \"")
                    .and_then(|rest| rest.strip_suffix("\";"))
                    .unwrap_or_else(|| panic!("{name}: malformed directive `{line}`"));
                let (krate, module) = target.split_once(':').unwrap();
                if krate == env!("CARGO_PKG_NAME") {
                    assert!(
                        PUBLISHED.contains(&module),
                        "{name}: {target} is not published"
                    );
                    assert_ne!(module, *name, "{name}: includes itself");
                    assert!(contract(module).is_some(), "{name}: {target}");
                    continue;
                }
                assert_eq!(krate, "quirin-provider-libc", "{name}: {target}");
                assert!(
                    quirin_provider_libc::PUBLISHED.contains(&module),
                    "{name}: {target} is not published"
                );
                assert!(quirin_provider_libc::contract(module).is_some());
                includes += 1;
            }
        }
        assert!(includes > 0, "no contract includes a libc module");
    }

    /// The index is exactly the `.qcore` tree on disk, byte for byte: a module
    /// added under `contracts/` without an index entry, or an entry without its
    /// file, fails here rather than being silently omitted.
    #[test]
    fn index_is_exactly_the_contract_tree() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts");
        let mut on_disk = Vec::new();
        // Card W45-TEST-HYGIENE: the tracked contract tree only; an
        // untracked or ignored file under `contracts/` is not a module.
        for path in super::tracked_files::tracked_files(&root) {
            assert!(!path.is_symlink(), "symbolic link: {}", path.display());
            let name = path.strip_prefix(&root).unwrap().to_str().unwrap();
            on_disk.push((
                name.replace('\\', "/"),
                std::fs::read_to_string(&path).unwrap(),
            ));
        }
        on_disk.sort();
        let indexed: Vec<_> = CONTRACTS
            .iter()
            .map(|(name, text)| (name.to_string(), text.to_string()))
            .collect();
        assert_eq!(indexed, on_disk);
        assert_eq!(contract(CONTRACTS[0].0), Some(CONTRACTS[0].1));
        assert_eq!(contract("absent.qcore"), None);
    }

    #[test]
    fn core_and_plugin_custody_roots_partition_contracts() {
        let mut core_count = 0usize;
        let mut plugin_count = 0usize;
        for (name, _) in CONTRACTS {
            let core = is_core_contract(name);
            let plugin = is_plugin_contract(name);
            assert_ne!(
                core, plugin,
                "{name}: must belong to exactly one of core or plugin custody"
            );
            if core {
                core_count += 1;
            } else {
                plugin_count += 1;
            }
        }
        assert!(core_count > 0);
        assert!(plugin_count >= 3);
        assert!(is_plugin_contract("fluent_bit/plugins/out_s3/s3.qv"));
        assert!(is_core_contract("fluent_bit/fstore_storage.qv"));
        assert_eq!(
            core_custody_path(&["fstore_storage.qv"]),
            Path::new("fluent_bit").join("fstore_storage.qv")
        );
        assert_eq!(
            plugin_custody_path(&["out_s3", "s3.qv"]),
            Path::new("fluent_bit")
                .join("plugins")
                .join("out_s3")
                .join("s3.qv")
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts");
        assert!(contract_disk_path(&root, &["fluent_bit", "plugins", "out_s3", "s3.qv"]).is_file());
        assert!(contract_disk_path(&root, &["fluent_bit", "fstore_storage.qv"]).is_file());
    }
}
