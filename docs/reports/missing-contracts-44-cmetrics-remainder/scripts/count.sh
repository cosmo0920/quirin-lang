#!/bin/sh
# count.sh -- static call sites (calls/files) of the fifteen row-44-remainder
# and CMetrics-projection candidates across src/ and plugins/ of the prepared
# 1a9b0d532 checkout (each site listed), and the count inside lib/cmetrics/src,
# definitions and prototypes excluded; then every definition, macro or static
# inline of the candidates under lib/cmetrics.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
L=$S/lib/cmetrics
T=$(mktemp)
C="cmt_decode_opentelemetry_destroy cmt_decode_opentelemetry_create cmt_histogram_create cmt_metric_set_exp_hist_count cmt_metric_set_exp_hist_sum cmt_metric_hist_count_set cmt_metric_hist_sum_set cmt_metric_hist_set cmt_summary_quantile_set cmt_summary_sum_set cmt_summary_count_set cmt_untyped_set cmt_histogram_set_default cmt_summary_set_default cmt_exp_histogram_set_default"
X=":[0-9]+:(void|int|struct [a-z_]+ \\*)[ (]"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE "$X" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  lc=$(grep -rnP --include=*.c "\\b$f\\s*\\(" $L/src | grep -vE "$X" | wc -l)
  echo "$f fluent-bit $c/$fl lib/cmetrics/src $lc"
  sed "s|$S/||" $T | cut -c1-120
done
echo "== definitions, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" $L/src $L/include \
    | grep -v ";\$" | sed "s|$S/||"
done
rm -f "$T"
