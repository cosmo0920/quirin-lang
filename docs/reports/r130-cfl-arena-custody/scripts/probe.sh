#!/bin/sh
# probe.sh -- card R130-CFL-ARENA-EXT probe. For the eleven arena-taking CFL
# constructors, at Fluent Bit 1a9b0d532 and 046accf6 (prepared checkouts,
# read only): static call sites (calls/files) in src/ and plugins/, each
# listed; the sites whose arena argument is spelled NULL or 0; the sites in a
# function that tests `->arena != NULL` before the call; each definition,
# macro or static inline under lib/cfl; and whether any provider module
# already declares the name.
R=/home/cosmo/Documents/GitHub/quirin-lang
W=$(cd "$(dirname "$0")/../../../.." && pwd)
C="cfl_variant_create_from_bytes_in cfl_variant_create_from_bool_in cfl_variant_create_from_double_in cfl_variant_create_from_null_in cfl_kvlist_create_in cfl_array_create_in cfl_variant_create_from_string_s_in cfl_variant_create_from_int64_in cfl_variant_create_from_uint64_in cfl_variant_create_from_array_in cfl_variant_create_from_kvlist_in"
T=$(mktemp)
for rev in 1a9b0d532 046accf6; do
  S=$R/private/fb-$rev/fluent-bit-clang-source
  echo "#### revision $rev"
  total=0
  for f in $C; do
    grep -rnP --include=*.c "\\b$f\\s*\\(" "$S/src" "$S/plugins" \
      | grep -vE ":[0-9]+:(struct|size_t|int)[ (]" > "$T"
    c=$(wc -l < "$T"); fl=$(cut -d: -f1 "$T" | sort -u | wc -l)
    total=$((total + c))
    echo "$f $c/$fl"
    sed "s|$S/||" "$T" | cut -c1-140
  done
  echo "== total calls $total"
  echo "== arena argument spelled NULL (or 0) at the call"
  for f in $C; do
    n=$(grep -rnP --include=*.c "\\b$f\\s*\\(\\s*(NULL|0)\\s*[,)]" "$S/src" "$S/plugins" | wc -l)
    echo "$f $n"
  done
  echo "== calls whose arena argument is a member ->arena, in a file testing '->arena != NULL'"
  for file in $(grep -rlP --include=*.c "arena\\s*!=\\s*NULL" "$S/src" "$S/plugins"); do
    grep -nP "\\b(cfl_variant_create_from_\\w+_in|cfl_kvlist_create_in|cfl_array_create_in)\\s*\\(" "$file" \
      | sed "s|^|${file#$S/}:|"
  done
  echo "== calls inside lib/cfl/src (units of the prepared database)"
  grep -rnE "\\b(cfl_variant_create_from_(bytes|bool|double|null|string_s|int64|uint64|array|kvlist)_in|cfl_kvlist_create_in|cfl_array_create_in)\\s*\\(" "$S/lib/cfl/src" --include=*.c \
    | grep -vE "^[^:]+:[0-9]+:struct " | sed "s|$S/||"
  echo "== definitions, macros, static inlines under lib/cfl"
  for f in $C; do
    grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" "$S/lib/cfl/src" "$S/lib/cfl/include" \
      | sed "s|$S/||"
  done
done
echo "#### already declared under providers/*/contracts"
for f in $C; do
  n=$(grep -rlE "extern fn $f\\(" "$W"/providers/*/contracts | wc -l)
  echo "$f $n"
done
rm -f "$T"
