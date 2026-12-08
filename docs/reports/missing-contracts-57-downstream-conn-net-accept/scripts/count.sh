#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-57 candidates
# across src/ and plugins/ (definition lines and comment lines dropped) of the
# prepared 1a9b0d532 checkout, each site listed; then every definition,
# prototype, macro or static inline of the candidates under src/ and include/
# (linkage check); then any existing resource_contract_v1 declaration of a
# candidate under providers/.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
R=$(cd "$(dirname "$0")/../../../.." && pwd)
T=$(mktemp)
C="flb_downstream_worker_runtime_foreach flb_downstream_conn_event_accept flb_downstream_conn_pending_destroy flb_net_accept flb_net_dns_ctx_set flb_connection_destroy flb_connection_unset_connection_timeout flb_downstream_worker_runtime_start flb_downstream_pause flb_downstream_resume"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:(struct|char|flb_sds_t|int|void|size_t|flb_sockfd_t)[ *(]" \
    | grep -vE ":[0-9]+:[[:space:]]*(/\*|\*)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "== definitions, prototypes, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static.*\\b$f\\s*\\(" $S/src $S/include \
    | sed "s|$S/||"
done
echo "== FLB_HAVE_ACCEPT4 in the prepared compile database (src/flb_network.c entries)"
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-production/compile_commands.json
python3 -I -c 'import json,sys
for e in json.load(open(sys.argv[1])):
    if e["file"].endswith("src/flb_network.c"):
        a=e.get("command") or " ".join(e.get("arguments",[]))
        print(e["file"].split("fluent-bit-clang-source/")[-1], "-DFLB_HAVE_ACCEPT4" in a)' "$P"
echo "== existing declarations under providers/"
for f in $C; do
  printf '%s %s\n' "$f" "$(grep -rlw "extern fn $f" "$R/providers" | wc -l)"
done
rm -f "$T"
