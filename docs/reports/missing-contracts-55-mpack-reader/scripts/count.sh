#!/bin/sh
# count.sh -- static call sites (calls/files) of the eight row-55 candidates
# across src/ and plugins/ (*.c) of the prepared 1a9b0d532 checkout,
# definitions, prototypes and comment lines excluded, each site listed; then,
# for each bundled mpack copy, where each name is defined (an external
# function in mpack.c, or an MPACK_INLINE definition in mpack.h), and the
# calls from the cmetrics, ctraces and cprofiles sources.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="mpack_read_tag mpack_reader_error mpack_discard mpack_done_ext mpack_reader_init_data mpack_reader_remaining mpack_reader_flag_error mpack_skip_bytes"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:\s*(\*|\/\/)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "definitions and prototypes per bundled copy:"
for d in lib/mpack-amalgamation-1.1.1 lib/cmetrics/lib/mpack lib/ctraces/lib/mpack lib/cprofiles/lib/mpack; do
  echo "== $d"
  for f in $NAMES; do
    grep -nE "^[A-Za-z_].*[ *]$f\\(" $S/$d/src/mpack/mpack.h $S/$d/src/mpack/mpack.c | sed "s|$S/$d/src/mpack/||"
  done
done
echo "calls from bundled library sources (cmetrics, ctraces, cprofiles src/):"
for f in $NAMES; do
  n=$(grep -rnP "\\b$f\\s*\\(" $S/lib/cmetrics/src $S/lib/ctraces/src $S/lib/cprofiles/src | wc -l)
  echo "$f $n"
done
echo "reader callback setters and callback-installing initialisers (src, plugins, include, cmetrics/ctraces/cprofiles src):"
grep -rnE "mpack_reader_set_(error_handler|fill|skip|teardown|context)|mpack_reader_init_(stdfile|filename|stream)|mpack_reader_init\\(" \
  $S/src $S/plugins $S/include $S/lib/cmetrics/src $S/lib/ctraces/src $S/lib/cprofiles/src | sed "s|$S/||"
echo "(end of setter list)"
rm -f "$T"
