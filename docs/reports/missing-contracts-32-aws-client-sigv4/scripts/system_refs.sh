#!/bin/sh
# system_refs.sh -- occurrences of the row-32 candidates in each
# fluent-bit-system unit.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
# Whole names only: `flb_aws_error_reporter*` (src/flb_engine.c) is not a
# candidate.
P='\b(flb_sts_provider_create|flb_aws_client_destroy|flb_signv4_do|flb_aws_endpoint|flb_aws_error|flb_aws_aggregation_reset|flb_aws_print_xml_error|flb_aws_print_error|flb_aws_imds_destroy)\b'
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
done
