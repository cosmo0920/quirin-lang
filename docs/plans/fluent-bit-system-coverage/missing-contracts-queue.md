# Fluent Bit corpus: highest-leverage missing `resource_view` contracts

Measured against Fluent Bit `046accf6aded7906f66a1baf0202da349e521736` (`src/` + `plugins/`) and the `quirin-audit` corpus reports, after `cbcdac230` (1,003 `resource_view` functions contracted). C macros (`flb_errno`, `mk_list_entry`, `mk_list_foreach*`, `cfl_list_*`) are excluded.

> [!NOTE]
> Call counts are static call-site frequencies across `src/` and `plugins/` (measurement, not a safety claim). Each newly added `resource_contract_v1` declaration must still be audited against its pinned C body at `046accf6aded7906f66a1baf0202da349e521736`, pinned via `quirin-audit pin --source-root <checkout>`, and synced with `providers/contracts.py sync`.

## Priority queue

| Priority | Family & Provider Crate | Aggregate Call Sites | Top Uncontracted Functions (calls / files) | Status / Notes |
|---|---|---:|---|---|
| **1** | **MessagePack** (`quirin-provider-msgpack`) | ~2,739 calls / ~77 files | `msgpack_pack_str_body` (669/67), `msgpack_pack_str` (661/66), `msgpack_unpacked_destroy` (315/64), `msgpack_sbuffer_destroy` (219/71), `msgpack_pack_object` (214/43), `msgpack_pack_map` (194/63), `msgpack_sbuffer_init` (126/77), `msgpack_unpacked_init` (119/64), `msgpack_unpack_next` (117/62), `msgpack_pack_array` (105/41) | **Landed in `ec2becf4d`** (`msgpack/sbuffer.qv`, `msgpack/unpack.qv`: 7 functions; `msgpack_pack_*` are header `inline` wrappers). |
| **2** | **Log Event Encoder / Decoder** (`quirin-provider-fluent-bit`) | ~878 calls / ~77 files | `flb_log_event_decoder_destroy` (250/77), `flb_log_event_encoder_destroy` (178/74), `flb_log_event_encoder_rollback_record` (125/24), `flb_log_event_encoder_append_body_cstring` (117/18), `flb_log_event_encoder_append_body_values` (107/42), `flb_log_event_encoder_commit_record` (101/73) | **Landed in `ec2becf4d`** (`fluent_bit/log_event_encoder.qv`: 3 functions; `flb_log_event_encoder_destroy` & `flb_log_event_decoder_destroy` omitted fail-closed due to conditional `dynamically_allocated` free). |
| **3** | **HTTP Client, Upstream & Slist** (`quirin-provider-fluent-bit`) | ~909 calls / ~56 files | `flb_upstream_conn_release` (198/56), `flb_http_add_header` (188/43), `flb_output_get_property` (178/35), `flb_http_client_destroy` (177/54), `flb_slist_destroy` (168/38) | **Landed in `ec2becf4d`** (`fluent_bit/http_upstream_slist.qv`: all 5 functions). |
| **4** | **CMetrics Constructors & Setters** (`qcore-provider-cmetrics`) | ~968 calls / ~53 files | `cmt_gauge_set` (372/53), `cmt_gauge_create` (297/53), `cmt_counter_create` (169/33), `cmt_counter_set` (130/23) | **Landed** (`cmetrics/resource_metrics.qv`: all 4 functions; `cmt_counter_set` and `cmt_gauge_set` paired with `cmetrics/typed_setters.qv` in `contract_views`). |
| **5** | **Core Engine / Chunk / Hash Table** (`quirin-provider-fluent-bit`, `qcore-provider-chunkio`) | Report blockers | `flb_hash_table_del_ptr`, `flb_hash_table_get`, `flb_input_chunk_output_size_subtract`, `flb_input_chunk_get_tag`, `flb_input_chunk_down`, `flb_input_chunk_update_output_instances`, `flb_router_chunk_context_destroy`, `flb_config_map_destroy`, `flb_sched_timer_create`, `cio_chunk_get_content`, `cio_chunk_write_at` | **Landed** (`fluent_bit/engine_blockers.qv`: 8 functions; `chunkio/resource_content.qv`: 2 functions; `flb_hash_table_del_ptr` omitted fail-closed due to conditional `entry->val_size > 0` free). |

## Existing detailed `.qv` models not yet projected to `resource_view`

When adding `resource_view` projections for functions that already have detailed lifecycle/model contracts, quarantine the non-`resource_contract_v1` lifecycle model under a dedicated subdirectory (e.g. `cfl/lifetime/arena_lifetime.qv`) while keeping the `resource_contract_v1` projection in the crate's `resource_view` and verifying entailment in `qcore_contract::contract_views`:

- **CFL** (`quirin-provider-cfl`): `cfl_list_init`, `cfl_list_add`, `cfl_list_del`, `cfl_hash_64bits_reset`, `cfl_hash_64bits_update`, `cfl_hash_64bits_digest`, `cfl_atomic_*`, `cfl_arena_create_with_options`.
- **ChunkIO** (`qcore-provider-chunkio`): `cio_chunk_delete`, `cio_stream_delete`, `cio_memfs_close`, `cio_chunk_is_locked`, `cio_chunk_unlock`, `cio_error_reset`, `cio_chunk_counter_total_*`.
- **CMetrics** (`qcore-provider-cmetrics`): `cmt_map_create`, `cmt_map_metric_get`, `cmt_map_metric_get_val`, `cmt_map_metric_destroy`, `cmt_map_metrics_expire`, `cmt_opts_init`, `cmt_opts_exit`, `cmt_counter_allow_reset`, `cmt_metric_*` / `cmt_*_set`.
- **librdkafka** (`qcore-provider-librdkafka`): `rd_kafka_q_destroy_final`, `rd_refcnt_add0`, `rd_refcnt_sub0`, `rd_refcnt_destroy_final`, `rd_kafka_q_enq0`, `rd_kafka_q_deq0`.
- **Future architecture note (`CONTRACT-VIEW-BRIDGES-DECLARED`)**: migrate the Rust-written `const Bridge` definitions in `crates/qcore-contract/src/contract_views.rs` into declarative `.qv` contract modules and retire the Rust-side bridge constants once parity is verified.
