#!/bin/sh
# revisions.sh -- compare the librdkafka sources that define or decide the
# row-58 candidates at 1a9b0d532 with the three live-route revisions.
Q=/home/cosmo/Documents/GitHub/quirin-lang
A=$Q/private/fb-1a9b0d532/fluent-bit-clang-source
for R in private/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source \
         private/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source \
         private/live-inputs/private/w47-tail/attempt-1/prep/fluent-bit-clang-source; do
  B=$Q/$R
  echo "== $R"
  ls -d $B/lib/librdkafka-* 2>/dev/null | sed "s|$Q/||"
  for f in rdkafka.c rdkafka_conf.c rdkafka_conf.h rdkafka_topic.c rdkafka_topic.h \
           rdkafka_queue.c rdkafka_queue.h rdkafka_op.c rdkafka_interceptor.c \
           rdkafka_cert.c rdkafka_int.h rdkafka_plugin.c; do
    if cmp -s $A/lib/librdkafka-2.15.0/src/$f $B/lib/librdkafka-2.15.0/src/$f; then
      echo "   $f identical"
    else
      echo "   $f DIFFERS"
    fi
  done
done
