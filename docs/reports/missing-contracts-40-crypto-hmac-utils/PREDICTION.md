# MISSING-CONTRACTS-40-CRYPTO-HMAC-UTILS prediction

Written after the probe (`2b2e03d34`), before the semantic commit. Base
`99e33064a`. A prediction, not a measurement.

The card adds one provider module, `fluent_bit/crypto_hmac_utils.qv`, with ten
`resource_contract_v1` declarations (`flb_unescape_string`,
`flb_crypto_cleanup`, `flb_utils_timer_consume`, `flb_crypto_sign_simple`,
`flb_hmac_simple`, `flb_hash_simple_batch`, `flb_sds_list_destroy_str_array`,
`flb_utils_uuid_v4_gen`, `flb_time_msleep`, `flb_time_diff`) and omits
`flb_utils_split_free_entry` fail-closed. It changes no analyser code. A
declaration can only change a row that calls one of these functions.

Probe ([run/probe-call-sites.txt](run/probe-call-sites.txt),
[run/probe-system-refs.txt](run/probe-system-refs.txt)): of the eight
fluent-bit-system units only `src/flb_engine.c` calls a candidate:
`flb_utils_timer_consume` twice (`:1121`, `:1127`), both inside
`flb_engine_handle_event` (`:1108`). That row keeps other uncontracted
callees on the base (`flb_engine_flush`, `flb_engine_adaptive_flush_update`,
`flb_input_collector_fd`, `flb_me_fd_event`, `flb_sp_fd_event`, none declared
under `providers/*/contracts` at `99e33064a`, and the unit-local
`flb_engine_manager`, itself blocked by `flb_engine_flush`), so removing the
`flb_utils_timer_consume` blocker cannot make it Safe; a borrow-only
declaration cannot make it Unsafe. No system row can move:

```measure-prediction
route system
none
```

(Row 37 of the same batch may declare `flb_engine_flush`; this prediction is
for this card on its own base. Even with that declaration the row keeps the
other four uncontracted callees.)

Opt-in current is not run by this card (the integrator measures it once for
the batch). Where its selection reads a calling unit (`src/flb_parser_decoder.c`,
`src/flb_oauth2.c`, `src/flb_signv4*.c`, `src/aws/flb_aws_msk_iam.c`,
`src/flb_hash.c`, `src/flb_crypto.c`, `src/flb_utils.c`,
`src/flb_record_accessor.c`, `src/flb_cfl_record_accessor.c`,
`src/flb_metrics_exporter.c`, `src/flb_input*.c`,
`src/stream_processor/flb_sp.c`, `src/flb_pipe.c`, `src/flb_reload.c`, and
the plugin units listed in the probe), a caller row blocked only by one of
the ten calls could move Unknown -> Safe. `flb_sds_list_destroy_str_array`
is the one release: its argument comes from the undeclared
`flb_sds_list_create_str_array`, so a caller's array stays untracked and the
release adds no leak or double-free candidate there.
