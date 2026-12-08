#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-59 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, each site
# listed; then every definition, macro or static inline of the candidates
# under lib/cmetrics/src and lib/cmetrics/include; then any existing
# resource v1 declaration under providers/*/contracts.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
L=$S/lib/cmetrics
R=$(cd "$(dirname "$0")/../../../.." && pwd)
T=$(mktemp)
C="cmt_encode_text_create cmt_encode_text_destroy cmt_label_add cmt_encode_opentelemetry_create cmt_gauge_get_val cmt_encode_msgpack_create cmt_encode_opentelemetry_destroy cmt_histogram_buckets_create_size cmt_counter_get_val cmt_decode_prometheus_create"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:\\s*(/?\\*|//)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "== definitions, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" $L/src $L/include \
    | sed "s|$S/||"
done
echo "== existing extern fn declarations under providers/*/contracts (base tree)"
for f in $C; do
  n=$(grep -rnE "extern fn $f\\(" "$R"/providers/*/contracts | wc -l)
  echo "$f $n"
done
rm -f "$T"
