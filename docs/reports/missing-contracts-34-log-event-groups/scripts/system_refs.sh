#!/bin/sh
# system_refs.sh -- occurrences of each row-34 candidate in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='flb_log_event_encoder_get_error_description|flb_log_event_decoder_create|flb_log_event_encoder_reset_record|flb_log_event_encoder_dynamic_field_flush|flb_log_event_decoder_decode_timestamp|flb_log_event_decoder_get_error_description|flb_log_event_encoder_group_init|flb_log_event_encoder_group_header_end|flb_log_event_encoder_group_end|flb_log_event_encoder_dynamic_field_scope_leave|flb_log_event_encoder_append_string\b'
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cE "$P" $S/$f)"
done
