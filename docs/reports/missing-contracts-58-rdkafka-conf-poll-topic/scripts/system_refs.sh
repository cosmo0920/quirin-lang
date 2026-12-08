#!/bin/sh
# system_refs.sh -- calls of the ten row-58 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(rd_kafka_conf_set|rd_kafka_err2str|rd_kafka_last_error|rd_kafka_poll|rd_kafka_topic_name|rd_kafka_name|rd_kafka_conf_set_opaque|rd_kafka_conf_destroy|rd_kafka_destroy|rd_kafka_topic_destroy)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
