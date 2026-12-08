#!/bin/sh
# revdiff.sh -- diff src/flb_compression.c (and the decompressor files it
# dispatches to) of the prepared 1a9b0d532 checkout against each live
# route's tree.
B=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
L=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
for r in 66910c10:build/cycle19/c-gateway-wave-pin \
         046accf6:private/w45-fb/w46-external-callee-contracts/attempt-1 \
         6d12f29c:private/w47-tail/attempt-1/prep; do
  n=${r%%:*}; d=$L/${r#*:}/fluent-bit-clang-source
  for f in src/flb_compression.c src/flb_gzip.c src/flb_zstd.c src/flb_snappy.c include/fluent-bit/flb_compression.h; do
    echo "== $n $f"
    diff "$B/$f" "$d/$f"
  done
done
