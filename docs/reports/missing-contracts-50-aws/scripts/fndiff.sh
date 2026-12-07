#!/bin/sh
# Compare each named function body (definition line to first column-0 '}') across revisions.
B=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
Q=/home/cosmo/Documents/GitHub/quirin-lang
ext() { awk -v pat="$2" '$0 ~ pat {on=1} on {print} on && /^}/ {exit}' "$1"; }
set -- "src/flb_gzip.c:^int flb_gzip_compress\\(" "src/flb_zstd.c:^int flb_zstd_compress\\(" "src/flb_snappy.c:^int flb_snappy_compress\\(" "src/aws/flb_aws_credentials.c:^int try_lock_provider\\(" "src/aws/flb_aws_credentials.c:^void unlock_provider\\(" "src/aws/flb_aws_compress.c:^static int flb_snappy_compress_wrapper\\(" "src/aws/flb_aws_compress.c:^int flb_aws_compression_compress\\("
for t in private/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source private/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source private/live-inputs/private/w47-tail/attempt-1/prep/fluent-bit-clang-source; do
  echo "=== $t"
  for spec in "$@"; do
    f=${spec%%:*}; p=${spec#*:}
    a=$(ext "$B/$f" "$p"); b=$(ext "$Q/$t/$f" "$p")
    if [ -z "$b" ]; then echo "ABSENT $p"; elif [ "$a" = "$b" ]; then echo "same $p"; else echo "DIFF $p"; fi
  done
done
