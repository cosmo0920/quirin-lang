#!/bin/sh
# probe.sh -- queue row #58 candidates at the prepared 1a9b0d532 checkout:
# (1) static call sites (calls/files) in src/ + plugins/ (every line naming
# the function followed by `(`), with each site listed; (2) each definition
# and prototype in the bundled lib/librdkafka-2.15.0/src/ (a real external
# function, not a macro or static inline); (3) existing declarations of the
# name in any provider module (resource or other view).
R=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
S=$R/fluent-bit-clang-source
K=$S/lib/librdkafka-2.15.0/src
W=$(cd "$(dirname "$0")/../../../.." && pwd)
C="rd_kafka_conf_set rd_kafka_err2str rd_kafka_last_error rd_kafka_poll rd_kafka_topic_name rd_kafka_name rd_kafka_conf_set_opaque rd_kafka_conf_destroy rd_kafka_destroy rd_kafka_topic_destroy"
T=$(mktemp)
echo "== call sites (src/ + plugins/)"
for f in $C; do
  grep -rnP --include=*.c --include=*.h "\\b$f\\s*\\(" $S/src $S/plugins > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | sed 's/^/    /'
done
echo "== definitions and prototypes (lib/librdkafka-2.15.0/src/)"
for f in $C; do
  echo "-- $f"
  grep -rnP "^\\s*#\\s*define\\s+$f\\b" $K | sed "s|$S/||;s/^/   macro: /"
  grep -nP "^[A-Za-z_][A-Za-z0-9_ *]*\\b$f\\s*\\([^;]*$" $K/*.c | sed "s|$S/||;s/^/   def: /"
  grep -nP "^RD_EXPORT[^;]*\\b$f\\s*\\(" $K/rdkafka.h | sed 's/^/   rdkafka.h: /'
  grep -nP "^RD_EXPORT\\s*$" -A2 $K/rdkafka.h | grep -P "\\b$f\\s*\\(" | sed 's/^/   rdkafka.h (after RD_EXPORT): /'
  grep -rnP "static\\s+RD_INLINE[^;]*\\b$f\\s*\\(" $K | sed "s|$S/||;s/^/   static inline: /"
done
echo "== existing provider declarations"
for f in $C; do
  grep -rnP "extern fn $f\\(" "$W/providers" | sed "s|$W/||;s/^/   /"
done
rm -f "$T"
