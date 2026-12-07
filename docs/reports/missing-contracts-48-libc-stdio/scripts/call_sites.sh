#!/bin/sh
# call_sites.sh -- the row-48 call sites at 1a9b0d532, from the R130-REFILL
# measurement (measure_uncontracted.py) rerun on this card's tree.
# Usage: call_sites.sh <out-dir>   (writes candidates.tsv, sites.tsv there)
W=$(cd "$(dirname "$0")/../../../.." && pwd)
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
python3 "$W/docs/reports/missing-contracts-queue-refill-r130/scripts/measure_uncontracted.py" "$S" "$W" "$1" >/dev/null
P='^(fputs|fgets|fputc|readdir|freeaddrinfo|fscanf|strtok|getaddrinfo|unlinkat|realpath)\t'
grep -P "$P" "$1/candidates.tsv" | cut -f1-3
grep -P "$P" "$1/sites.tsv" | while IFS="$(printf '\t')" read -r f file line; do
  printf '%s %s:%s: %s\n' "$f" "$file" "$line" "$(sed -n "${line}p" "$S/$file" | tr -s ' \t' ' ')"
done
