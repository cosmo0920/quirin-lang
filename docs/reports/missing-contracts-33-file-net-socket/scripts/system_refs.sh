#!/bin/sh
# system_refs.sh -- calls of the ten row-33 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(flb_net_socket_nonblocking|flb_socket_error|flb_file_fopen_safe|flb_file_open_safe|flb_connection_reset_io_timeout|flb_net_dns_lookup_context_cleanup|flb_net_socket_set_rcvtimeout|flb_file_rename_safe|flb_file_unlink_safe|flb_net_udp_connect)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
