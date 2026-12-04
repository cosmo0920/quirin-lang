#!/bin/sh
# count.sh -- static call sites (calls/files) of the eleven row-34 candidates
# across src/ and plugins/ of the prepared 1a9b0d532 checkout, definitions
# excluded, each site listed; then any macro or static inline of that name in
# include/, and any existing declaration under providers/*/contracts.
# Run from the worktree root.
S=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
T=$(mktemp)
for f in flb_log_event_encoder_get_error_description flb_log_event_decoder_create \
         flb_log_event_encoder_reset_record flb_log_event_encoder_dynamic_field_flush \
         flb_log_event_decoder_decode_timestamp flb_log_event_decoder_get_error_description \
         flb_log_event_encoder_group_init flb_log_event_encoder_group_header_end \
         flb_log_event_encoder_group_end flb_log_event_encoder_dynamic_field_scope_leave \
         flb_log_event_encoder_append_string; do
  grep -rnP --include=*.c "\\b$f\\s*\\(" $S/src $S/plugins \
    | grep -vE ":[0-9]+:(int|const char \*|struct flb_log_event_decoder \*)" > $T
  c=$(wc -l < $T); fl=$(cut -d: -f1 $T | sort -u | wc -l)
  echo "$f $c/$fl"
  sed "s|$S/||" $T | cut -c1-120
  grep -rnE "define $f\\b|static inline.*\\b$f\\b" $S/include | sed "s|$S/||"
  grep -rln "fn $f\\b" providers/*/contracts | sed 's/^/  ALREADY DECLARED: /'
done
rm -f "$T"
