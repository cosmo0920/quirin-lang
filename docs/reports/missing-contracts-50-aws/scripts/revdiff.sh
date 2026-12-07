#!/bin/sh
# Compare the candidate bodies' source files between 1a9b0d532 and the three live-route trees.
B=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
Q=/home/cosmo/Documents/GitHub/quirin-lang
for t in private/live-inputs/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source private/live-inputs/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source private/live-inputs/private/w47-tail/attempt-1/prep/fluent-bit-clang-source; do
  echo "=== $t"
  for f in src/aws/flb_aws_util.c src/aws/flb_aws_credentials.c src/aws/flb_aws_error_reporter.c src/aws/flb_aws_compress.c src/flb_gzip.c src/flb_zstd.c src/flb_snappy.c; do
    if [ -f "$Q/$t/$f" ]; then
      if cmp -s "$B/$f" "$Q/$t/$f"; then echo "same $f"; else echo "DIFF $f"; fi
    else echo "MISSING $f"; fi
  done
done
