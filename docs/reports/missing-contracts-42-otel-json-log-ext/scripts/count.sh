#!/bin/sh
# count.sh -- static call sites (calls/files) of the eight row-42 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then any macro or static inline and
# the definitions.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="flb_otel_utils_find_map_entry_by_key flb_log_metrics_destroy flb_otel_utils_json_payload_append_converted_value flb_opentelemetry_logs_json_cfl_destroy flb_otel_utils_clone_kvlist_from_otlp_json_array flb_otel_utils_json_payload_get_wrapped_value flb_json_mut_obj_add_int flb_log_cache_destroy"
ALT="flb_otel_utils_find_map_entry_by_key|flb_log_metrics_destroy|flb_otel_utils_json_payload_append_converted_value|flb_opentelemetry_logs_json_cfl_destroy|flb_otel_utils_clone_kvlist_from_otlp_json_array|flb_otel_utils_json_payload_get_wrapped_value|flb_json_mut_obj_add_int|flb_log_cache_destroy"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int) " > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
echo "macros / static inlines:"
grep -rnE "define ($ALT)\\b|static inline.*\\b($ALT)\\b" $S/include $S/src | sed "s|$S/||"
echo "definitions:"
grep -rnE "^[a-z].*\\b($ALT)\\s*\\(" $S/src | sed "s|$S/||"
rm -f "$T"
