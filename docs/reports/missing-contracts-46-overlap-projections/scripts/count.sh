#!/bin/sh
# count.sh -- static call sites (calls/files) of the thirteen row-46 / CFL-bullet
# candidates across src/ and plugins/ of the prepared 1a9b0d532 checkout
# (and, separately, the bundled lib/ sources), definitions and prototypes
# excluded, each src/plugins site listed; then every definition, macro or
# static inline of the candidates under src/, include/ and lib/cfl/.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
C="flb_output_net_default cfl_atomic_store cfl_atomic_load cfl_atomic_compare_exchange flb_input_instance_exit flb_input_pause flb_output_new flb_filter_new cfl_list_init cfl_hash_64bits_reset cfl_hash_64bits_update cfl_hash_64bits_digest cfl_arena_create_with_options"
X=':[0-9]+:(void|int|uint64_t|struct [a-z_]+ \*)[ (]'
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE "$X" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  l=$(grep -rnP --include=*.c "\\b$f\\s*\\(" $S/lib | grep -vE "$X" | wc -l)
  echo "$f $c/$fl (lib/: $l)"
  sed "s|$S/||" $T | cut -c1-120
done
echo "== definitions, macros, static inlines"
for f in $C; do
  grep -rnE "^[A-Za-z].*\\b$f\\s*\\(|define $f\\b|static inline.*\\b$f\\b" \
      $S/src $S/include $S/lib/cfl/src $S/lib/cfl/include \
    | grep -vE ';[[:space:]]*$' | sed "s|$S/||"
done
rm -f "$T"
