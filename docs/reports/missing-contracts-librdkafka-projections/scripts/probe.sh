#!/bin/sh
# probe.sh -- for the six librdkafka-bullet candidates at the prepared
# 1a9b0d532 checkout: (1) static call sites (calls/files) in src/ + plugins/
# and in the bundled lib/librdkafka-2.15.0/src/, definitions, prototypes and
# macro heads excluded; (2) every definition, prototype, macro and static
# inline form; (3) the configuration that selects between the macro and
# inline arms of rd.h (generated config.h of the prepared production build).
R=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532
S=$R/fluent-bit-clang-source
K=$S/lib/librdkafka-2.15.0/src
C="rd_kafka_q_destroy_final rd_refcnt_add0 rd_refcnt_sub0 rd_refcnt_destroy_final rd_kafka_q_enq0 rd_kafka_q_deq0"
T=$(mktemp)
echo "== call sites (src/ + plugins/; lib/librdkafka-2.15.0/src/)"
for f in $C; do
  grep -rnP --include=*.c --include=*.h "\\b$f\\s*\\(" $S/src $S/plugins > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  grep -rnP --include=*.c --include=*.h "\\b$f\\s*\\(" $K \
    | grep -vP "(void|int)\\s+$f\\s*\\(|^[^:]+:[0-9]+:$f\\s*\\(|define\\s+$f\\b" > $T
  lc=$(wc -l < $T); lf=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f src+plugins $c/$fl; librdkafka $lc/$lf"
done
echo "== definitions, prototypes, macros, static inlines (lib/librdkafka-2.15.0/src/)"
for f in $C; do
  echo "-- $f"
  grep -rnP "^\\s*#\\s*define\\s+$f\\b|^static\\s+RD_INLINE.*\\b$f\\s*\\(|^void\\s+$f\\s*\\(|^$f\\s*\\(" $K | sed "s|$S/||"
  grep -rnP -B1 "^$f\\s*\\(" $K | grep -P 'static|RD_INLINE' | sed "s|$S/||"
  n=$(grep -rlw "$f" $S/lib $S/src $S/include $S/plugins | wc -l)
  echo "   files naming it anywhere under lib/ src/ include/ plugins/: $n"
done
echo "== rd.h refcount arm selection"
grep -nP 'HAVE_ATOMICS_32\b' $R/fluent-bit-clang-production/lib/librdkafka-2.15.0/generated/config.h
grep -nP 'RD_REFCNT_USE_LOCKS|define rd_refcnt_add0|rd_refcnt_sub0\(rd_refcnt_t' $K/rd.h
rm -f "$T"
