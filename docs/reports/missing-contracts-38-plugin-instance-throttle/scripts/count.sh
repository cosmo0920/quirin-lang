#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-38 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then every definition, macro or
# static inline of the candidates under src/ and include/.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
C="flb_input_collector_start flb_filter_instance_destroy flb_output_throttle_snapshot flb_output_throttle_admit flb_custom_instance_destroy flb_output_throttle_metrics_update flb_input_chunk_append_raw flb_input_name_exists flb_input_instance_init flb_processor_instance_get_property"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:(void|int|const char) \\*?$f\\(" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
echo "== definitions, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" $S/src $S/include \
    | sed "s|$S/||"
done
rm -f "$T"
