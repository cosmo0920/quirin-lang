#!/bin/sh
# LIVE-ROUTES-REBASELINE step 0: fetch Fluent Bit from its public repository
# (never the user's checkout) into the shared inputs base, and verify the three
# pinned revisions the live routes audit are present.
# usage: fetch-upstream.sh [INPUTS_BASE]
set -u
base="${1:-/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs}"
up="$base/upstream"
mkdir -p "$up" || exit 2
if [ ! -d "$up/fluent-bit/.git" ]; then
  git clone --no-checkout https://github.com/fluent/fluent-bit.git "$up/fluent-bit" || exit 3
fi
status=0
for rev in 66910c10a4d7eafa810b84229cf2dcf7b0f26f97 \
           046accf6aded7906f66a1baf0202da349e521736 \
           90978ac6a59e96d19621108f63e115eb4cd1c576; do
  if ! git -C "$up/fluent-bit" cat-file -e "$rev^{commit}" 2>/dev/null; then
    git -C "$up/fluent-bit" fetch origin "$rev" || true
  fi
  if git -C "$up/fluent-bit" cat-file -e "$rev^{commit}" 2>/dev/null; then
    echo "present $rev $(git -C "$up/fluent-bit" rev-parse "$rev^{tree}")"
  else
    echo "MISSING $rev"; status=4
  fi
done
exit $status
