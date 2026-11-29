#!/bin/sh
# Card OTEL-PROTO-NULL-CONDITIONAL-READING (after FORGET-PUBLISHED-STALE-MARK's
# run.sh): run.sh NAME TAR [ROUTES] -- extract TAR (an archive of the
# measured revision) into private/onc/side-NAME, build its release
# quirin-audit, and run the routes named in ROUTES (default
# "otel,system,optin"): `otel` the opt-in current route over the five OTLP
# codec units (otel-selection.json), `optin` the whole opt-in current route,
# `system` the fluent-bit-system route; each with the null property on.
W=/home/cosmo/Documents/GitHub/quirin-lang/.claude/worktrees/agent-a3d5778c6a0121fb9
S=$W/docs/reports/otel-proto-null-conditional-reading/scripts
P=/home/cosmo/Documents/GitHub/quirin-lang/private/fb-046accf6
N=$1
T=$W/private/onc/side-$N
ROUTES=${3:-otel,system,optin}
if [ ! -x "$T/target/release/quirin-audit" ]; then
  mkdir -p "$T"
  tar -x -C "$T" -f "$2" || exit 2
  mkdir -p "$T/third_party/libevent"
  tar -x -C "$T/third_party/libevent" -f "$W/private/onc/libevent.tar" || exit 2
  (cd "$T" && sh /home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh \
    cargo build --release -p qcore-audit --bin quirin-audit > "$W/private/onc/build-$N.log" 2>&1)
  echo $? > "$W/private/onc/build-$N.exit"
fi
sha256sum "$T/target/release/quirin-audit" > "$W/private/onc/binary-$N.sha256"
for r in $(echo "$ROUTES" | tr ',' ' '); do
  case $r in
    otel) sh "$S/opt-in-current.sh" "$T" "$W/private/onc/otel-$N" "$T/target/release/quirin-audit" "$P" "$S/otel-selection.json" ;;
    optin) sh "$S/opt-in-current.sh" "$T" "$W/private/onc/optin-$N" "$T/target/release/quirin-audit" "$P" ;;
    system) sh "$S/system.sh" "$T" "$W/private/onc/system-$N" ;;
  esac
done
