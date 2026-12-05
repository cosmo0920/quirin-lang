#!/bin/sh
# live_revisions.sh -- for each live route's audited Fluent Bit tree, whether
# each of the seven declared row-38 functions exists (definition count under
# src/), its call sites in the eight fluent-bit-system units, and a
# whitespace-normalised diff of each existing body against 1a9b0d532.
L=/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs
R=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-1a9b0d532/fluent-bit-clang-source
F="flb_filter_instance_destroy flb_custom_instance_destroy flb_input_name_exists flb_processor_instance_get_property flb_output_throttle_admit flb_output_throttle_snapshot flb_output_throttle_metrics_update"
SYS="plugins/in_storage_backlog/sb.c src/flb_input_chunk.c src/flb_storage.c src/flb_task.c src/flb_engine.c src/flb_engine_dispatch.c src/flb_scheduler.c src/flb_output.c"
body() { awk -v f="$2" '$0 ~ "^[a-z].*[ *]" f "\\(" {p=1} p {print} p && /^}/ {exit}' "$1" | tr -s ' \t' ' '; }
for spec in "66910c10 $L/build/cycle19/c-gateway-wave-pin/fluent-bit-clang-source" \
            "046accf6 $L/private/w45-fb/w46-external-callee-contracts/attempt-1/fluent-bit-clang-source" \
            "6d12f29c $L/private/w47-tail/attempt-1/prep/fluent-bit-clang-source"; do
  set -- $spec; rev=$1; T=$2
  echo "== $rev"
  for f in $F; do
    def=$(grep -rlE "^[a-z].*[ *]$f\\(" "$T/src" | head -1)
    if [ -z "$def" ]; then echo "$f: absent"; continue; fi
    rel=${def#$T/}
    if [ "$(body "$def" "$f")" = "$(body "$R/$rel" "$f")" ]; then d=identical; else d=differs; fi
    echo "$f: $rel body $d vs 1a9b0d532"
  done
  n=0
  for u in $SYS; do
    c=$(grep -cE "flb_output_throttle_(admit|snapshot|metrics_update)\\s*\\(" "$T/$u" 2>/dev/null)
    n=$((n + ${c:-0}))
  done
  echo "system-unit calls of the three throttle functions: $n"
done
