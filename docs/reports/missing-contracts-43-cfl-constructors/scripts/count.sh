#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-43 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, each site
# listed; then the call sites whose first (arena) argument is the literal
# NULL, for the six arena-taking `*_in` constructors; then every definition,
# macro or static inline of the candidates under lib/cfl/src and
# lib/cfl/include.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
L=$S/lib/cfl
T=$(mktemp)
C="cfl_array_resizable cfl_variant_create_from_null cfl_sds_alloc cfl_variant_create_from_bytes_in cfl_kvlist_create_in cfl_object_create cfl_variant_create_from_null_in cfl_variant_create_from_bool_in cfl_variant_create_from_double_in cfl_array_create_in"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:(struct|size_t|int)[ (]" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "== arena argument spelled NULL (or 0) at the call"
for f in cfl_variant_create_from_bytes_in cfl_kvlist_create_in cfl_variant_create_from_null_in cfl_variant_create_from_bool_in cfl_variant_create_from_double_in cfl_array_create_in; do
  n=$(grep -rnP --include=*.c "\\b$f\\s*\\(\\s*(NULL|0)\\s*[,)]" $S/src $S/plugins | wc -l)
  echo "$f $n"
done
echo "== definitions, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" $L/src $L/include \
    | sed "s|$S/||"
done
rm -f "$T"
