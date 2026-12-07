#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-53 candidates and
# of OSSL_PROVIDER_unload (the release OSSL_PROVIDER_try_load's result would
# need) across src/ and plugins/ of the prepared 1a9b0d532 checkout, each site
# listed (comment-only lines dropped); then whether any provider load path
# already declares one; then each candidate's declaration in the pinned
# OpenSSL 3.5.5 headers (a function prototype, not a macro).
#   sh count.sh REPO_ROOT
R=${1:-.}
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
C="ERR_get_error BN_free OSSL_PROVIDER_try_load EVP_md5 BIO_new_mem_buf RAND_bytes EVP_default_properties_is_fips_enabled OPENSSL_thread_stop SSL_state_string_long X509_STORE_add_cert OSSL_PROVIDER_unload"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:\\s*(//|\\*|/\\*)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "== already declared on a provider load path (extern fn NAME()"
for f in $C; do
  n=$(grep -rlE "extern fn $f\\(" $R/providers --include=*.qv | wc -l)
  echo "$f $n"
done
echo "== macro definitions in the system OpenSSL 3.5.5 headers"
for f in $C; do
  n=$(grep -rnE "define[[:space:]]+$f\\b" /usr/include/openssl | wc -l)
  echo "$f $n"
done
rm -f "$T"
