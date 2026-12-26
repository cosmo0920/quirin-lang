| sub-shape | sole functions mentioning | sole functions blocked by it alone | owner / reason | sample |
|---|---:|---:|---|---|
| `several` | 0 | 60 |  | `cat_summary_values`, `unpack_context_external_metadata`, `unpack_context_internal_metadata` |
| `uncontracted-callee-unread-actual` | 49 | 32 | contracts (rule 12k cannot name: an actual it does not read) | `unpack_metric_otlp`, `unpack_opts_desc`, `unpack_opts_name` |
| `pointer-member-read-actual` | 22 | 17 | callee's mode or another premise of the statement | `cio_chunk_get_content_end_pos`, `cio_file_resize`, `cio_file_native_open` |
| `root:call-result` | 19 | 17 | see premise table | `cmt_labels_add_kv`, `cmt_labels_create`, `ctr_attributes_create` |
| `formal-array-element-released` | 12 | 12 | rule 5k / W45-MEMBER-RELEASE-PREMISES (by design) | `rd_kafka_AclBinding_destroy_array`, `rd_kafka_AlterConsumerGroupOffsets_destroy_array`, `rd_kafka_ConfigResource_destroy_array` |
| `owned-result-into-formal-member` | 14 | 10 | MEMBER-EFFECT-STORES (rule 38i names it) | `otel_span_set_attributes`, `otel_span_set_events`, `rd_kafkap_Fetch_reply_tags_set_topic` |
| `union-member-access` | 14 | 9 | rule 10w residual | `LZ4_resetStream_fast`, `LZ4_compressHC2_continue`, `LZ4_compressHC2_limitedOutput_continue` |
| `indirect-call` | 11 | 9 | rule 11p | `compare_label_keys`, `cJSON_New_Item`, `cJSON_free` |
| `owned-result-into-local-member` | 11 | 9 | rule 61 (1) where the base is alias-spelled; else B08 premises | `rd_kafka_DeleteRecords_new`, `rd_kafka_ElectLeaders_new`, `rd_kafka_ListOffsetsResultInfo_new` |
| `nested-return-op-req` | 18 | 8 | contract: rd_kafka_op_err_destroy (cross-unit, uncontracted) | `rd_kafka_mock_broker_add`, `rd_kafka_mock_broker_decommission`, `rd_kafka_mock_broker_remove_from_metadata` |
| `log-macro-actuals` | 13 | 8 | contract/decision: rd_kafka_log0 (callback, class 1) | `rd_kafka_broker_feature_disable`, `rd_kafka_broker_feature_enable`, `rd_kafka_broker_features_set` |
| `member-released-parent-kept` | 18 | 7 | rule 38j / MEMBER-EFFECT-SUMMARY | `destroy_temporary_metric_labels`, `destroy_temporary_metric_labels`, `destroy_label_list` |
| `sub-object-address-actual` | 15 | 7 | callee's mode or another premise | `get_header_u32`, `set_header_u32`, `rd_kafka_Uuid_copy` |
| `pointer-name-into-member` | 17 | 6 | decision class 1 (retained_by) / rule 10v | `cio_set_log_callback`, `PartitionMemberInfo_new`, `rd_kafka_op_new_cb` |
| `pointer-other-store` | 15 | 5 | rule 10v (identity-carrying value) | `create_reference`, `ut_populate_internal_broker_metadata`, `rd_kafka_sasl_cyrus_cb_getrealm` |
| `union-member-pointer-store` | 18 | 4 | rule 10w (a pointer store through a union refuses) | `kvlist_fetch_string`, `LZ4_attach_HC_dictionary`, `rd_kafka_q_op_err` |
| `custody-free-read-other` | 6 | 4 | ?: / cast / descriptor | `cio_file_native_close`, `rd_kafka_broker_weight_usable`, `rd_kafka_q_pop_serve_maybe_consume` |
| `form:aggregate-value` | 6 | 4 | see premise table | `LZ4F_freeCDict`, `LZ4F_freeCompressionContext`, `LZ4F_freeDecompressionContext` |
| `pointer-arithmetic-store` | 5 | 4 | rule 10v (identity-carrying value) | `LZ4_renormDictT`, `buf_write`, `mk_ptr_create` |
| `root:file-scope` | 4 | 3 | see premise table | `rd_kafka_stats_emit_toppar`, `clear_unit_test_data`, `unit_test_telemetry_decoded_int64` |
| `root:static-local` | 3 | 3 | see premise table | `rd_kafka_offset2str`, `rd_kafka_fetch_pos2str`, `do_unittest_illegal_extension_keys_should_fail` |
| `embedded-list-address` | 4 | 2 | container custody (rd_list_*): decision class 1 / rule 46 | `pack_static_labels`, `rd_kafka_mock_sharegroup_target_assignment_new` |
| `queue-macro-iteration` | 5 | 1 | rule 5l list iteration residual | `rd_kafka_mock_error_stack_find` |
| `refcount-keep-stored` | 4 | 1 | decision class 3 (reference counts) | `rd_kafka_op_new_reply` |
| `store:custody-free` | 2 | 1 | see premise table | `rd_hdr_iter_next` |
| `no-evaluated-path` | 1 | 1 | see premise table | `rd_kafka_topic_cmp_rkt` |
| `lock-or-atomic-address` | 6 | 0 | nested borrowed calls (rule 14a: one call) / uncontracted |  |
| `form:cast` | 2 | 0 | see premise table |  |
| `two-borrowed-calls` | 1 | 0 | rule 14a (`do not admit two calls`) |  |

total sole functions 244
