#!/bin/sh
# system_refs.sh -- calls of the fifteen candidates in each fluent-bit-system
# unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(cmt_decode_opentelemetry_destroy|cmt_decode_opentelemetry_create|cmt_histogram_create|cmt_metric_set_exp_hist_count|cmt_metric_set_exp_hist_sum|cmt_metric_hist_count_set|cmt_metric_hist_sum_set|cmt_metric_hist_set|cmt_summary_quantile_set|cmt_summary_sum_set|cmt_summary_count_set|cmt_untyped_set|cmt_histogram_set_default|cmt_summary_set_default|cmt_exp_histogram_set_default)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
