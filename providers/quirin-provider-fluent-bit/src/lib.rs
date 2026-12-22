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
        "fluent_bit/aws/aws_client_sigv4.qv",
        include_str!("../contracts/fluent_bit/aws/aws_client_sigv4.qv"),
    ),
    (
        "fluent_bit/aws/aws_generator_locks_compress.qv",
        include_str!("../contracts/fluent_bit/aws/aws_generator_locks_compress.qv"),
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
        "fluent_bit/cf_ra_cond_ext.qv",
        include_str!("../contracts/fluent_bit/cf_ra_cond_ext.qv"),
    ),
    (
        "fluent_bit/compress_parser_strptime.qv",
        include_str!("../contracts/fluent_bit/compress_parser_strptime.qv"),
    ),
    (
        "fluent_bit/config_format/cf_ra_cond_ext.qv",
        include_str!("../contracts/fluent_bit/config_format/cf_ra_cond_ext.qv"),
    ),
    (
        "fluent_bit/crypto_hmac_utils.qv",
        include_str!("../contracts/fluent_bit/crypto_hmac_utils.qv"),
    ),
    (
        "fluent_bit/downstream_conn_net_accept.qv",
        include_str!("../contracts/fluent_bit/downstream_conn_net_accept.qv"),
    ),
    (
        "fluent_bit/downstream_tls_session.qv",
        include_str!("../contracts/fluent_bit/downstream_tls_session.qv"),
    ),
    (
        "fluent_bit/engine_blockers.qv",
        include_str!("../contracts/fluent_bit/engine_blockers.qv"),
    ),
    (
        "fluent_bit/engine_sched_router.qv",
        include_str!("../contracts/fluent_bit/engine_sched_router.qv"),
    ),
    (
        "fluent_bit/event_decoder_metrics_env.qv",
        include_str!("../contracts/fluent_bit/event_decoder_metrics_env.qv"),
    ),
    (
        "fluent_bit/file_net_socket.qv",
        include_str!("../contracts/fluent_bit/file_net_socket.qv"),
    ),
    (
        "fluent_bit/flb_chunk_trace.qv",
        include_str!("../contracts/fluent_bit/flb_chunk_trace.qv"),
    ),
    (
        "fluent_bit/flb_downstream.qv",
        include_str!("../contracts/fluent_bit/flb_downstream.qv"),
    ),
    (
        "fluent_bit/flb_event.qv",
        include_str!("../contracts/fluent_bit/flb_event.qv"),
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
        "fluent_bit/flb_mp.qv",
        include_str!("../contracts/fluent_bit/flb_mp.qv"),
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
        "fluent_bit/flb_pipe.qv",
        include_str!("../contracts/fluent_bit/flb_pipe.qv"),
    ),
    (
        "fluent_bit/flb_ring_buffer.qv",
        include_str!("../contracts/fluent_bit/flb_ring_buffer.qv"),
    ),
    (
        "fluent_bit/flb_upstream.qv",
        include_str!("../contracts/fluent_bit/flb_upstream.qv"),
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
        "fluent_bit/http_client_ext.qv",
        include_str!("../contracts/fluent_bit/http_client_ext.qv"),
    ),
    (
        "fluent_bit/http_common_downstream.qv",
        include_str!("../contracts/fluent_bit/http_common_downstream.qv"),
    ),
    (
        "fluent_bit/http_response_props_time.qv",
        include_str!("../contracts/fluent_bit/http_response_props_time.qv"),
    ),
    (
        "fluent_bit/http_server_lifecycle.qv",
        include_str!("../contracts/fluent_bit/http_server_lifecycle.qv"),
    ),
    (
        "fluent_bit/http_srv_aws_otel_ml.qv",
        include_str!("../contracts/fluent_bit/http_srv_aws_otel_ml.qv"),
    ),
    (
        "fluent_bit/http_upstream_slist.qv",
        include_str!("../contracts/fluent_bit/http_upstream_slist.qv"),
    ),
    (
        "fluent_bit/http_upstream_tls_ht.qv",
        include_str!("../contracts/fluent_bit/http_upstream_tls_ht.qv"),
    ),
    (
        "fluent_bit/ingest_filter_task_sqldb.qv",
        include_str!("../contracts/fluent_bit/ingest_filter_task_sqldb.qv"),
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
        "fluent_bit/io_hash_metrics_fstore.qv",
        include_str!("../contracts/fluent_bit/io_hash_metrics_fstore.qv"),
    ),
    (
        "fluent_bit/json_mut.qv",
        include_str!("../contracts/fluent_bit/json_mut.qv"),
    ),
    (
        "fluent_bit/kv_fstore_lock_engine.qv",
        include_str!("../contracts/fluent_bit/kv_fstore_lock_engine.qv"),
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
        "fluent_bit/log_event_groups.qv",
        include_str!("../contracts/fluent_bit/log_event_groups.qv"),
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
        "fluent_bit/mp_array_json_regex.qv",
        include_str!("../contracts/fluent_bit/mp_array_json_regex.qv"),
    ),
    (
        "fluent_bit/mp_chunk_record_pack.qv",
        include_str!("../contracts/fluent_bit/mp_chunk_record_pack.qv"),
    ),
    (
        "fluent_bit/mp_cobj_json_time.qv",
        include_str!("../contracts/fluent_bit/mp_cobj_json_time.qv"),
    ),
    (
        "fluent_bit/mp_cobj_pack_ext.qv",
        include_str!("../contracts/fluent_bit/mp_cobj_pack_ext.qv"),
    ),
    (
        "fluent_bit/mp_pack_aws_sqldb.qv",
        include_str!("../contracts/fluent_bit/mp_pack_aws_sqldb.qv"),
    ),
    (
        "fluent_bit/multiline/multiline_lifecycle.qv",
        include_str!("../contracts/fluent_bit/multiline/multiline_lifecycle.qv"),
    ),
    (
        "fluent_bit/null_deref.qv",
        include_str!("../contracts/fluent_bit/null_deref.qv"),
    ),
    (
        "fluent_bit/oauth2_lifecycle.qv",
        include_str!("../contracts/fluent_bit/oauth2_lifecycle.qv"),
    ),
    (
        "fluent_bit/opentelemetry/otel_json_log_ext.qv",
        include_str!("../contracts/fluent_bit/opentelemetry/otel_json_log_ext.qv"),
    ),
    (
        "fluent_bit/otel_json_log_ext.qv",
        include_str!("../contracts/fluent_bit/otel_json_log_ext.qv"),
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
        "fluent_bit/pack_json_utils.qv",
        include_str!("../contracts/fluent_bit/pack_json_utils.qv"),
    ),
    (
        "fluent_bit/parser_lua.qv",
        include_str!("../contracts/fluent_bit/parser_lua.qv"),
    ),
    (
        "fluent_bit/pipe_event_channel.qv",
        include_str!("../contracts/fluent_bit/pipe_event_channel.qv"),
    ),
    (
        "fluent_bit/plugin_ctx_slist_upstream.qv",
        include_str!("../contracts/fluent_bit/plugin_ctx_slist_upstream.qv"),
    ),
    (
        "fluent_bit/plugin_instance_throttle.qv",
        include_str!("../contracts/fluent_bit/plugin_instance_throttle.qv"),
    ),
    (
        "fluent_bit/plugins/in_elasticsearch.qv",
        include_str!("../contracts/fluent_bit/plugins/in_elasticsearch.qv"),
    ),
    (
        "fluent_bit/plugins/in_opentelemetry.qv",
        include_str!("../contracts/fluent_bit/plugins/in_opentelemetry.qv"),
    ),
    (
        "fluent_bit/plugins/in_tail.qv",
        include_str!("../contracts/fluent_bit/plugins/in_tail.qv"),
    ),
    (
        "fluent_bit/plugins/out_es.qv",
        include_str!("../contracts/fluent_bit/plugins/out_es.qv"),
    ),
    (
        "fluent_bit/plugins/out_opentelemetry.qv",
        include_str!("../contracts/fluent_bit/plugins/out_opentelemetry.qv"),
    ),
    (
        "fluent_bit/plugins/out_s3.qv",
        include_str!("../contracts/fluent_bit/plugins/out_s3.qv"),
    ),
    (
        "fluent_bit/plugins/processor_content_modifier.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_content_modifier.qv"),
    ),
    (
        "fluent_bit/plugins/processor_fts.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_fts.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sampling.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sampling.qv"),
    ),
    (
        "fluent_bit/plugins/processor_sql.qv",
        include_str!("../contracts/fluent_bit/plugins/processor_sql.qv"),
    ),
    (
        "fluent_bit/plugins/storage_backlog.qv",
        include_str!("../contracts/fluent_bit/plugins/storage_backlog.qv"),
    ),
    (
        "fluent_bit/plugins/win32/in_winevtlog.qv",
        include_str!("../contracts/fluent_bit/plugins/win32/in_winevtlog.qv"),
    ),
    (
        "fluent_bit/ra_decoder_regex.qv",
        include_str!("../contracts/fluent_bit/ra_decoder_regex.qv"),
    ),
    (
        "fluent_bit/record_accessor/cf_ra_cond_ext.qv",
        include_str!("../contracts/fluent_bit/record_accessor/cf_ra_cond_ext.qv"),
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
        "fluent_bit/sched_proxy_hs.qv",
        include_str!("../contracts/fluent_bit/sched_proxy_hs.qv"),
    ),
    (
        "fluent_bit/sds_lifetime.qv",
        include_str!("../contracts/fluent_bit/sds_lifetime.qv"),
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
        "fluent_bit/teardown_oauth_pipe_net.qv",
        include_str!("../contracts/fluent_bit/teardown_oauth_pipe_net.qv"),
    ),
    (
        "fluent_bit/time.qv",
        include_str!("../contracts/fluent_bit/time.qv"),
    ),
    (
        "fluent_bit/tls/sched_proxy_hs.qv",
        include_str!("../contracts/fluent_bit/tls/sched_proxy_hs.qv"),
    ),
    (
        "fluent_bit/unicode/unicode_conv.qv",
        include_str!("../contracts/fluent_bit/unicode/unicode_conv.qv"),
    ),
    (
        "fluent_bit/unicode/unicode_file_fstore_ha.qv",
        include_str!("../contracts/fluent_bit/unicode/unicode_file_fstore_ha.qv"),
    ),
    (
        "fluent_bit/unicode_file_fstore_ha.qv",
        include_str!("../contracts/fluent_bit/unicode_file_fstore_ha.qv"),
    ),
    (
        "fluent_bit/wasm.qv",
        include_str!("../contracts/fluent_bit/wasm.qv"),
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
        assert!(is_plugin_contract("fluent_bit/plugins/out_s3.qv"));
        assert!(is_core_contract("fluent_bit/fstore_storage.qv"));
        assert_eq!(
            core_custody_path(&["fstore_storage.qv"]),
            Path::new("fluent_bit").join("fstore_storage.qv")
        );
        assert_eq!(
            plugin_custody_path(&["out_s3.qv"]),
            Path::new("fluent_bit").join("plugins").join("out_s3.qv")
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("contracts");
        assert!(contract_disk_path(&root, &["fluent_bit", "plugins", "out_s3.qv"]).is_file());
        assert!(contract_disk_path(&root, &["fluent_bit", "fstore_storage.qv"]).is_file());
    }
}
