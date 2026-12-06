## Proposed rows

| Priority | Family & Provider Crate | Aggregate Call Sites | Top Uncontracted Functions (calls / files) | Status / Notes |
|---|---|---:|---|---|
| **47** | **POSIX Mutex & Thread Lifecycle** (`quirin-provider-libc`) | 191 calls / 58 files | `pthread_mutex_destroy` (100/34), `pthread_mutex_init` (62/47), `pthread_create` (10/10), `pthread_mutex_trylock` (4/4), `pthread_exit` (4/3), `pthread_cond_broadcast` (4/2), `pthread_mutexattr_init` (2/2), `pthread_attr_destroy` (2/1), `pthread_condattr_destroy` (2/1), `pthread_attr_init` (1/1) | **Open** (measured at `1a9b0d532`). Census-unit callers: `pthread_mutex_destroy`: input 8; `pthread_mutex_init`: input 3, task 1; `pthread_mutexattr_init`: input 1; `pthread_condattr_destroy`: input 2. Read first: `pthread_create` (function-pointer-param). |
| **48** | **libc Stdio, Directory, Resolver & String Helpers** (`quirin-provider-libc`) | 153 calls / 43 files | `fputs` (29/3), `fgets` (24/18), `fputc` (24/5), `readdir` (15/10), `freeaddrinfo` (13/5), `fscanf` (10/7), `strtok` (10/6), `getaddrinfo` (10/5), `unlinkat` (10/5), `realpath` (8/5) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. |
| **49** | **JSON Pack, Plugin String Properties & URL/Utils** (`quirin-provider-fluent-bit`) | 140 calls / 71 files | `flb_pack_json` (42/27), `flb_utils_set_plugin_string_property` (35/4), `flb_utils_url_split` (16/15), `flb_pack_json_state` (16/12), `flb_utils_error` (15/4), `flb_utils_read_file` (7/6), `flb_pack_json_recs` (5/5), `flb_msgpack_expand_map` (4/4) | **Open** (measured at `1a9b0d532`). Census-unit callers: `flb_utils_set_plugin_string_property`: filter 2, input 14, output 18. |
| **50** | **AWS Client Generator, Credential-Provider Locks & Compression** (`quirin-provider-fluent-bit`) | 92 calls / 25 files | `flb_aws_client_generator` (27/13), `try_lock_provider` (18/5), `unlock_provider` (18/5), `removeProtocol` (7/5), `is_error_reporting_enabled` (6/4), `flb_aws_compression_get_type` (4/4), `flb_aws_compression_compress` (4/3), `flb_read_file` (4/3), `flb_aws_xml_error` (4/2) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. |
| **51** | **Scheduler Timer Callbacks, Plugin Proxy, HTTP Server Endpoints, Lock & SQLDB** (`quirin-provider-fluent-bit`) | 87 calls / 44 files | `flb_sched_timer_cb_create` (23/19), `flb_plugin_proxy_symbol` (23/2), `flb_hs_register_endpoint` (13/10), `flb_lock_init` (7/6), `flb_sqldb_last_id` (7/6), `flb_upstream_get_config_map` (5/4), `flb_tls_get_config_map` (5/3), `flb_sched_timer_cb_destroy` (4/4) | **Open** (measured at `1a9b0d532`). Census-unit callers: `flb_sched_timer_cb_create`: input 1, output 1; `flb_upstream_get_config_map`: input 1, output 1; `flb_tls_get_config_map`: input 1, output 1; `flb_sched_timer_cb_destroy`: input 1, output 1. Read first: `flb_sched_timer_cb_create` (function-pointer-param). |
| **52** | **Compression, Parser & Regex Helpers** (`quirin-provider-fluent-bit`) | 80 calls / 49 files | `flb_gzip_compress` (26/21), `flb_parser_do` (18/13), `flb_regex_parse` (8/7), `flb_strptime` (7/4), `flb_parser_decoder_do` (5/5), `flb_decompress` (4/4), `flb_decompression_context_create` (4/4), `flb_zstd_compress` (4/4), `flb_decompression_context_get_append_buffer` (4/3) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. Read first: `flb_regex_parse` (function-pointer-param). |
| **53** | **OpenSSL Error Queue, BIGNUM/RSA & Provider Loading** (`quirin-provider-openssl`) | 75 calls / 9 files | `ERR_get_error` (40/5), `BN_free` (10/1), `OSSL_PROVIDER_try_load` (4/1), `EVP_md5` (3/3), `BIO_new_mem_buf` (3/2), `RAND_bytes` (3/2), `EVP_default_properties_is_fips_enabled` (3/1), `OPENSSL_thread_stop` (3/1), `SSL_state_string_long` (3/1), `X509_STORE_add_cert` (3/1) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. |
| **54** | **Pipe & Event Channel Lifecycle** (`quirin-provider-fluent-bit`) | 69 calls / 21 files | `flb_pipe_event_channel_create` (14/8), `flb_pipe_close` (14/6), `flb_pipe_create` (13/11), `flb_pipe_set_nonblocking` (12/7), `flb_pipe_destroy` (12/6), `flb_pipe_write_all` (4/3) | **Open** (measured at `1a9b0d532`). Census-unit callers: `flb_pipe_event_channel_create`: input 1, output 1; `flb_pipe_create`: input 1; `flb_pipe_write_all`: output 2. Read first: `flb_pipe_create` has a non-`resource_view` model (`fluent_bit/result_range.qv`): a `#view_of` projection. |
| **55** | **mpack Reader & Tag Helpers** (`quirin-provider-mpack`) | 64 calls / 3 files | `mpack_read_tag` (21/3), `mpack_reader_error` (14/3), `mpack_discard` (6/2), `mpack_done_ext` (5/1), `mpack_reader_init_data` (5/1), `mpack_reader_remaining` (5/1), `mpack_reader_flag_error` (4/1), `mpack_skip_bytes` (4/1) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. |
| **56** | **CFL Variant & KVList Builders, SDS & Arena Options** (`quirin-provider-cfl`) | 58 calls / 24 files | `cfl_variant_create_from_kvlist` (12/9), `cfl_variant_create_from_array` (10/8), `cfl_variant_create_from_bytes` (9/6), `cfl_kvlist_create_like` (5/2), `cfl_kvlist_insert_kvlist_s` (5/2), `cfl_arena_options_init` (4/4), `cfl_sds_increase` (4/4), `cfl_kvlist_contains` (3/3), `cfl_kvlist_fetch_s` (3/3), `cfl_sds_avail` (3/3) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. |
| **57** | **Downstream Worker, Connection Timeouts & Network Accept** (`quirin-provider-fluent-bit`) | 48 calls / 15 files | `flb_downstream_worker_runtime_foreach` (6/3), `flb_downstream_conn_event_accept` (5/5), `flb_downstream_conn_pending_destroy` (5/5), `flb_net_accept` (5/4), `flb_net_dns_ctx_set` (5/4), `flb_connection_destroy` (5/3), `flb_connection_unset_connection_timeout` (5/3), `flb_downstream_worker_runtime_start` (4/4), `flb_downstream_pause` (4/3), `flb_downstream_resume` (4/3) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. |
| **58** | **librdkafka Client Configuration, Poll & Topic Lifecycle** (`qcore-provider-librdkafka`) | 48 calls / 6 files | `rd_kafka_conf_set` (9/3), `rd_kafka_err2str` (8/3), `rd_kafka_last_error` (5/2), `rd_kafka_poll` (5/2), `rd_kafka_topic_name` (5/2), `rd_kafka_name` (4/1), `rd_kafka_conf_set_opaque` (3/3), `rd_kafka_conf_destroy` (3/2), `rd_kafka_destroy` (3/2), `rd_kafka_topic_destroy` (3/1) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. Read first: `rd_kafka_topic_name` has a non-`resource_view` model (`librdkafka/null_deref.qv`): a `#view_of` projection; `rd_kafka_destroy` has a non-`resource_view` model (`librdkafka/null_deref.qv`): a `#view_of` projection. |
| **59** | **CMetrics Encoders/Decoders, Labels & Value Getters** (`qcore-provider-cmetrics`) | 44 calls / 22 files | `cmt_encode_text_create` (5/5), `cmt_encode_text_destroy` (5/5), `cmt_label_add` (5/5), `cmt_encode_opentelemetry_create` (5/4), `cmt_gauge_get_val` (5/1), `cmt_encode_msgpack_create` (4/4), `cmt_encode_opentelemetry_destroy` (4/4), `cmt_histogram_buckets_create_size` (4/3), `cmt_counter_get_val` (4/1), `cmt_decode_prometheus_create` (3/3) | **Open** (measured at `1a9b0d532`). Census-unit callers: `cmt_histogram_buckets_create_size`: output 2. |
| **60** | **CTraces Resource/Scope/Span Builders & OTel Codec** (`qcore-provider-ctraces`) | 43 calls / 8 files | `ctr_encode_opentelemetry_destroy` (5/4), `ctr_resource_span_set_schema_url` (5/3), `ctr_scope_span_create` (5/3), `ctr_encode_opentelemetry_create` (4/4), `ctr_instrumentation_scope_create` (4/3), `ctr_resource_span_create` (4/3), `ctr_resource_span_get_resource` (4/3), `ctr_scope_span_set_instrumentation_scope` (4/3), `ctr_span_set_attribute_string` (4/2), `ctr_id_create_random` (4/1) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. |
| **61** | **Unicode Conversion, File Read, FStore & Upstream HA Helpers** (`quirin-provider-fluent-bit`) | 42 calls / 24 files | `flb_convert_to_local_internal` (6/6), `flb_convert_to_utf_internal` (6/6), `flb_fstore_create` (5/5), `flb_file_read` (5/4), `flb_fstore_file_inactive` (5/4), `flb_upstream_ha_node_get` (5/4), `flb_hash_table_create_with_ttl` (5/2), `flb_hash_table_set_case_sensitivity` (5/2) | **Open** (measured at `1a9b0d532`). Census-unit callers: none. |

## Previously queued, still undeclared (not re-listed)

| Function | calls/files | Recorded in | Hints |
|---|---:|---|---|
| `flb_log_event_decoder_destroy` | 260/80 | #2,#34 |  |
| `msgpack_pack_object` | 222/45 | #1 | by-value-param:msgpack_object |
| `flb_log_event_encoder_destroy` | 186/77 | #2 |  |
| `flb_output_set_context` | 59/52 | #15 |  |
| `flb_input_set_context` | 58/58 | #15 |  |
| `flb_sqldb_query` | 38/11 | #10 | function-pointer-param |
| `flb_filter_set_context` | 25/23 | #15 |  |
| `flb_sched_ctx_get` | 21/15 | #11,#37 | thread-local-read |
| `flb_ra_translate` | 21/13 | #12 | by-value-param:msgpack_object |
| `cfl_kvlist_insert_s` | 16/10 | #18 |  |
| `cfl_variant_create_from_string_s` | 16/6 | #18 |  |
| `flb_hash_table_del_ptr` | 13/6 | #5 |  |
| `flb_aws_imds_request` | 13/3 | #21 |  |
| `flb_http_client_request_destroy` | 12/1 | #19 |  |
| `cfl_kvlist_insert_string_s` | 11/4 | #26 |  |
| `flb_hs_buf_release` | 11/3 | #24 | function-pointer-param |
| `flb_utils_resolve_config_path` | 10/9 | #23 |  |
| `flb_downstream_conn_release` | 9/8 | #27 |  |
| `flb_downstream_destroy` | 9/8 | #27 |  |
| `flb_downstream_create` | 9/7 | #27 |  |
| `flb_sts_provider_create` | 9/7 | #32 |  |
| `flb_config_exit` | 9/2 | #37 |  |
| `flb_upstream_queue_get` | 9/2 | #39 |  |
| `flb_cf_create_from_file` | 8/8 | #39 |  |
| `flb_input_collector_start` | 8/6 | #38 |  |
| `flb_notification_cleanup` | 8/5 | #37 |  |
| `flb_http_stream_destroy` | 8/4 | #29 |  |
| `flb_input_instance_exit` | 8/4 | #38,#46 |  |
| `flb_mp_chunk_cobj_record_destroy` | 8/4 | #35 |  |
| `flb_log_event_decoder_create` | 7/7 | #34 |  |
| `flb_signv4_do` | 7/7 | #32 |  |
| `flb_mp_chunk_cobj_create` | 7/6 | #35 |  |
| `cfl_variant_create_from_bytes_in` | 7/5 | #43; in flight: R130-CFL-ARENA |  |
| `flb_engine_evl_set` | 7/5 | #37 |  |
| `flb_sched_timer_invalidate` | 7/5 | #37 |  |
| `cfl_kvlist_create_in` | 7/4 | #43; in flight: R130-CFL-ARENA |  |
| `flb_downstream_conn_event_resume` | 7/4 | #27 |  |
| `flb_engine_flush` | 7/4 | #37 |  |
| `flb_net_dns_lookup_context_cleanup` | 7/4 | #33 |  |
| `flb_input_pause` | 7/3 | #46 |  |
| `flb_output_new` | 6/6 | #46; in flight: R130-FLB-NEW-PENDING |  |
| `cfl_variant_create_from_bool_in` | 6/5 | #43; in flight: R130-CFL-ARENA |  |
| `cfl_variant_create_from_double_in` | 6/5 | #43; in flight: R130-CFL-ARENA |  |
| `cfl_variant_create_from_null_in` | 6/5 | #43; in flight: R130-CFL-ARENA |  |
| `cmt_histogram_create` | 6/5 | #44 |  |
| `flb_engine_evl_get` | 6/5 | #37 | thread-local-read |
| `flb_input_chunk_append_raw` | 6/5 | #38 |  |
| `cfl_array_create_in` | 6/4 | #43; in flight: R130-CFL-ARENA |  |
| `flb_downstream_conn_get` | 6/4 | #27 |  |
| `flb_tls_session_destroy` | 6/4 | #27 |  |
| `flb_utils_split_free_entry` | 6/3 | #40 |  |
| `flb_lua_pushmsgpack` | 6/2 | #41 |  |
| `flb_filter_new` | 5/5 | #46; in flight: R130-FLB-NEW-PENDING |  |
| `flb_input_http_server_options_init` | 5/5 | #29 |  |
| `flb_input_instance_init` | 5/5 | #38 |  |
| `flb_storage_input_create` | 5/5 | #28 |  |
| `flb_downstream_conn_event_call_parent` | 5/4 | #27 |  |
| `cio_chunk_is_locked` | 1/1 | bullet; in flight: R130-CIO-MODELS |  |

## Expected omission classes held out of the rows (calls >= 4)

| Function | crate | calls/files | Hint |
|---|---|---:|---|
| `flb_ra_get_value_object` | quirin-provider-fluent-bit | 52/17 | by-value-param:msgpack_object |
| `flb_coro_get` | quirin-provider-fluent-bit | 15/5 | thread-local-read |
| `msgpack_object_print` | quirin-provider-msgpack | 12/5 | by-value-param:msgpack_object |
| `flb_ra_get_kv_pair` | quirin-provider-fluent-bit | 11/7 | by-value-param:msgpack_object |
| `flb_context_get` | quirin-provider-fluent-bit | 8/2 | thread-local-read |
| `flb_ra_translate_check` | quirin-provider-fluent-bit | 7/4 | by-value-param:msgpack_object |
| `flb_ra_regex_match` | quirin-provider-fluent-bit | 4/3 | by-value-param:msgpack_object |
| `flb_engine_shutdown` | quirin-provider-fluent-bit | 4/2 | thread-local-read |
| `flb_ra_key_to_value_ext` | quirin-provider-fluent-bit | 4/2 | by-value-param:msgpack_object |
| `flb_sp_key_to_value` | quirin-provider-fluent-bit | 4/1 | by-value-param:msgpack_object |

## Classes without a provider crate (functions / calls)

- plugin-internal: 691 / 2464
- external-unclassified: 517 / 1646
- no-provider-crate:lib/luajit-c6ffc141: 66 / 874
- no-provider-crate:lib/sqlite: 24 / 525
- no-provider-crate:lib/yyjson-0.13.0: 40 / 93
- no-provider-crate:lib/wasm-micro-runtime-WAMR-2.4.1: 33 / 69
- no-provider-crate:lib/nghttp2-1.65.0: 24 / 53
- no-provider-crate:lib/jansson-e23f558: 6 / 35
- no-provider-crate:lib/jsmn: 2 / 29
- no-provider-crate:lib/zstd-1.5.7: 12 / 29
- no-provider-crate:lib/miniz: 4 / 28
- no-provider-crate:lib/cprofiles: 11 / 20

## Crate totals of the unqueued remainder (functions / calls)

- quirin-provider-fluent-bit: 869 / 2572
- quirin-provider-msgpack: 10 / 245
- quirin-provider-libc: 86 / 237
- quirin-provider-cfl: 29 / 142
- quirin-provider-openssl: 90 / 103
- qcore-provider-cmetrics: 39 / 66
- qcore-provider-ctraces: 40 / 58
- qcore-provider-libevent: 17 / 31
- qcore-provider-chunkio: 15 / 28
- quirin-provider-mpack: 13 / 27
- qcore-provider-librdkafka: 15 / 23
- quirin-provider-onigmo: 1 / 1
