#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-60 candidates and
# the one release this card adds (ctr_instrumentation_scope_destroy) across
# src/ and plugins/ (*.c) of the prepared 1a9b0d532 checkout, comment lines
# excluded, each site listed; then each name's definition and prototype in the
# bundled lib/ctraces, the calls from lib/ctraces/src, and any declaration of
# the name already under providers/ (run from the repository root).
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
C=$S/lib/ctraces
NAMES="ctr_encode_opentelemetry_destroy ctr_resource_span_set_schema_url ctr_scope_span_create ctr_encode_opentelemetry_create ctr_instrumentation_scope_create ctr_resource_span_create ctr_resource_span_get_resource ctr_scope_span_set_instrumentation_scope ctr_span_set_attribute_string ctr_id_create_random ctr_instrumentation_scope_destroy"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:\s*(\*|\/\/)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "definitions and prototypes in lib/ctraces:"
for f in $NAMES; do
  grep -rnE "^[A-Za-z_].*[ *]$f\\(" $C/src $C/include | sed "s|$C/||"
done
echo "calls from lib/ctraces/src (definitions excluded):"
for f in $NAMES; do
  n=$(grep -rnP "\\b$f\\s*\\(" $C/src | grep -vE ":[0-9]+:[A-Za-z_].*[ *]$f\\(" | wc -l)
  echo "$f $n"
done
echo "existing extern fn declarations under providers/:"
for f in $NAMES; do
  n=$(grep -rn "extern fn $f(" providers --include=*.qv | wc -l)
  echo "$f $n"
done
rm -f "$T"
