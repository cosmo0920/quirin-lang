#!/bin/sh
# count.sh -- static call sites (calls/files) of the nine row-32 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions and
# prototypes excluded, each site listed; then any macro or static inline.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
for f in flb_sts_provider_create flb_aws_client_destroy flb_signv4_do flb_aws_endpoint flb_aws_error flb_aws_aggregation_reset flb_aws_print_xml_error flb_aws_print_error flb_aws_imds_destroy; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|char|flb_sds_t|struct flb_aws_provider) " > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
done
grep -rnE "define (flb_sts_provider_create|flb_aws_|flb_signv4_do)|static inline.*(flb_sts_provider_create|flb_aws_|flb_signv4_do)" $S/include
rm -f "$T"
