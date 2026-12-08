#!/bin/sh
# system_refs.sh -- calls of the ten row-53 candidates in each
# fluent-bit-system unit of the prepared 1a9b0d532 checkout.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
P='\b(ERR_get_error|BN_free|OSSL_PROVIDER_try_load|EVP_md5|BIO_new_mem_buf|RAND_bytes|EVP_default_properties_is_fips_enabled|OPENSSL_thread_stop|SSL_state_string_long|X509_STORE_add_cert)\s*\('
for f in plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c; do
  printf '%s %s\n' "$f" "$(grep -cP "$P" $S/$f)"
  grep -nP "$P" $S/$f || true
done
