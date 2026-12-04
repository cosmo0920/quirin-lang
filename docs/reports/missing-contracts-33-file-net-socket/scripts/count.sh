#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-33 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then every definition, macro or
# static inline of the candidates under src/ and include/.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
C="flb_net_socket_nonblocking flb_socket_error flb_file_fopen_safe flb_file_open_safe flb_connection_reset_io_timeout flb_net_dns_lookup_context_cleanup flb_net_socket_set_rcvtimeout flb_file_rename_safe flb_file_unlink_safe flb_net_udp_connect"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:(void|int|FILE \\*[a-z_]+|flb_sockfd_t)[ (]" > $T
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
