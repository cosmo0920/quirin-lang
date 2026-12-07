#!/bin/sh
# count.sh -- static call sites (calls/files) of the eight row-54 candidates
# across src/ and plugins/ (*.c) of the prepared 1a9b0d532 checkout,
# definitions, prototypes and comment lines excluded, each site listed; then
# any macro or static inline, the definitions and the include/ prototypes.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
NAMES="flb_pipe_event_channel_create flb_pipe_close flb_pipe_create flb_pipe_set_nonblocking flb_pipe_destroy flb_pipe_write_all"
ALT="flb_pipe_event_channel_create|flb_pipe_close|flb_pipe_create|flb_pipe_set_nonblocking|flb_pipe_destroy|flb_pipe_write_all"
T=$(mktemp)
for f in $NAMES; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins | grep -vE ":[0-9]+:(void|int|ssize_t|int64_t|struct [a-z_]+ \\*?) *\\*?$f" | grep -vE ":[0-9]+:\s*(\*|\/\/)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-140
done
echo "macros / static inlines:"
grep -rnE "define ($ALT)\\b|static inline.*\\b($ALT)\\b" $S/include $S/src | sed "s|$S/||"
echo "definitions:"
grep -rnE "^[a-zA-Z].*\\b($ALT)\\s*\\(" $S/src | grep -v ";" | sed "s|$S/||"
echo "prototypes in include/:"
grep -rnE "\\b($ALT)\\s*\\(" $S/include | sed "s|$S/||"
rm -f "$T"
