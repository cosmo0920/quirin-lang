#!/bin/sh
# system_refs.sh -- calls of the ten row-57 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(flb_downstream_worker_runtime_foreach|flb_downstream_conn_event_accept|flb_downstream_conn_pending_destroy|flb_net_accept|flb_net_dns_ctx_set|flb_connection_destroy|flb_connection_unset_connection_timeout|flb_downstream_worker_runtime_start|flb_downstream_pause|flb_downstream_resume)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
