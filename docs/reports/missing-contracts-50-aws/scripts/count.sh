#!/bin/sh
# count.sh -- static call sites (calls/files) of the nine row-50 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, each site
# listed; then every definition, prototype, macro or static inline of the
# candidates under src/ and include/ (linkage check); then any existing
# resource_contract_v1 declaration of a candidate under providers/.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
R=$(cd "$(dirname "$0")/../../../.." && pwd)
T=$(mktemp)
C="flb_aws_client_generator try_lock_provider unlock_provider removeProtocol is_error_reporting_enabled flb_aws_compression_get_type flb_aws_compression_compress flb_read_file flb_aws_xml_error"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:(struct|char|flb_sds_t|int|void)[ *(]" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "== definitions, prototypes, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static.*\\b$f\\s*\\(" $S/src $S/include \
    | sed "s|$S/||"
done
echo "== existing declarations under providers/"
for f in $C; do
  printf '%s %s\n' "$f" "$(grep -rlw "extern fn $f" "$R/providers" | wc -l)"
done
rm -f "$T"
