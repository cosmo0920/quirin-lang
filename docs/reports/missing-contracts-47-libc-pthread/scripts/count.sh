#!/bin/sh
# count.sh -- static call sites (calls/files) of the ten row-47 candidates
# across src/ and plugins/ (*.c) of the prepared 1a9b0d532 checkout, each
# site listed; then any definition, macro or wrapper of a candidate name in
# the Fluent Bit tree (src/, include/, plugins/), which would shadow libc.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
C="pthread_mutex_destroy pthread_mutex_init pthread_create pthread_mutex_trylock pthread_exit pthread_cond_broadcast pthread_mutexattr_init pthread_attr_destroy pthread_condattr_destroy pthread_attr_init"
for f in $C; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-160
done
echo "== definitions, macros or wrappers of a candidate name in src/ include/ plugins/"
for f in $C; do
  grep -rnE "define $f\\b|^[A-Za-z].*[ *]$f\\s*\\([^;]*$" $S/src $S/include $S/plugins \
    | sed "s|$S/||"
done
echo "== first-argument shape of the in-place lifecycle calls (&NAME, &member, other)"
for f in pthread_mutex_init pthread_mutex_destroy pthread_mutexattr_init pthread_attr_init pthread_attr_destroy pthread_condattr_destroy; do
  grep -rhoP --include=*.c "\\b$f\\s*\\(\\s*\\K[^,)]*" $S/src $S/plugins > $T
  n=$(grep -cE '^&[A-Za-z_][A-Za-z0-9_]*$' $T); m=$(grep -cE '^&.*(->|\.)' $T)
  echo "$f &NAME=$n &member=$m other=$(( $(wc -l < $T) - n - m ))"
done
rm -f "$T"
