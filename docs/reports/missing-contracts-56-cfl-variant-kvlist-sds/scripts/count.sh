#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-56 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, each site
# listed; then the `referenced` argument of every cfl_variant_create_from_bytes
# call; then every definition, macro or static inline of the candidates under
# lib/cfl/src and lib/cfl/include; then any existing resource v1 declaration.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
L=$S/lib/cfl
R=$(cd "$(dirname "$0")/../../../.." && pwd)
T=$(mktemp)
C="cfl_variant_create_from_kvlist cfl_variant_create_from_array cfl_variant_create_from_bytes cfl_kvlist_create_like cfl_kvlist_insert_kvlist_s cfl_arena_options_init cfl_sds_increase cfl_kvlist_contains cfl_kvlist_fetch_s cfl_sds_avail"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:(struct|size_t|int|void|cfl_sds_t)[ (]" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "== cfl_variant_create_from_bytes: third argument (with the next two lines)"
grep -rnP -A2 --include=*.c "\\bcfl_variant_create_from_bytes\\s*\\(" $S/src $S/plugins \
  | sed "s|$S/||" | cut -c1-140
echo "== definitions, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" $L/src $L/include \
    | sed "s|$S/||"
done
echo "== existing extern fn declarations under providers/*/contracts (base tree)"
for f in $C; do
  n=$(grep -rnE "extern fn $f\\(" "$R"/providers/*/contracts | wc -l)
  echo "$f $n"
done
rm -f "$T"
