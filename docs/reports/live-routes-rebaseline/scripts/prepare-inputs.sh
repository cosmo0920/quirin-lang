#!/bin/sh
# LIVE-ROUTES-REBASELINE step 2: prepare every live route's untracked inputs
# under the shared inputs base, at the layout crates/quirin-audit-plugin-measure/
# inputs/live.json names, with the recorded preparation route of each:
#
#   corpus, twelve-home  build/cycle19/c-gateway-wave-pin + provider-packages-wave20
#       `prepare clang-build` at 66910c10 (the port of the retired
#       prepare_cycle19_clang_audit.py the wave-20 re-pin ran), its
#       fluent-bit-clang-production database copied unchanged into
#       <source>/build/ ("the recorded route detail",
#       docs/reports/archive/waves-20-39/wave20-corpus), `prepare monkey` over
#       that source (the port of the Cycle 19 Monkey script), and
#       providers/package.py build of the wave-20 composed tree 3f37cd075.
#   system   private/w45-fb/w46-external-callee-contracts/attempt-1
#       `prepare` at 046accf6 (w45-fb-backlog-custody/scripts/prepare-attempt.sh,
#       which W46 ran as attempt-1).
#   slice    private/w47-tail/attempt-1/prep
#       `git archive 90978ac6` committed as one synthetic commit outside the
#       repository, then `prepare` of that commit
#       (w47-tail-pause-bindings/scripts/prepare-attempt.sh).
#
# Every prepare runs the 2b48530ce tool (build-tools.sh says why) with Ubuntu
# Clang 21.1.8 at /usr/lib/llvm-21/bin. Fluent Bit comes only from the public
# clone fetch-upstream.sh made.
#
# usage: prepare-inputs.sh STEP... (corpus providers system slice)
set -u
base="${INPUTS_BASE:-/home/cosmo/Documents/GitHub/quirin-lang/private/live-inputs}"
tool="$base/tools/prepare-2b48530ce"
qa="$tool/target/release/quirin-audit"
upstream="$base/upstream/fluent-bit"
clang=/usr/lib/llvm-21/bin/clang
clangxx=/usr/lib/llvm-21/bin/clang++
# The original corpus database spells its compiler /usr/bin/clang (committed
# echo: docs/reports/cjson-detach-same-item/artifacts/actual-frame/
# production-preprocess-1/command.json); system and slice spell the llvm-21 path.
corpus_clang="${CORPUS_CLANG:-/usr/bin/clang}"
corpus_clangxx="${CORPUS_CLANGXX:-/usr/bin/clang++}"
logs="$base/logs"
mkdir -p "$logs" || exit 2
PATH="/usr/lib/llvm-21/bin:$PATH"; export PATH

# Host prerequisite: every original database was configured with Cyrus SASL
# found (FLB_HAVE_KAFKA_SASL, the librdkafka SASL units: 1,415 / 1,419 / 1,421
# entries). Without libsasl2's pkg-config file CMake silently drops them.
if [ "${ALLOW_NO_SASL:-0}" != 1 ] && ! pkg-config --exists libsasl2; then
  echo "refusing: pkg-config finds no libsasl2 (install libsasl2-dev); ALLOW_NO_SASL=1 overrides"
  exit 7
fi
# librdkafka's own CMake finds CURL and ZSTD quietly (find_package QUIET):
# without them rdhttp.c, rdkafka_sasl_oauthbearer_oidc.c and rdkafka_zstd.c
# drop out, 3 entries per database. The originals have all three.
if [ "${ALLOW_NO_CURL_ZSTD:-0}" != 1 ] && \
   { ! pkg-config --exists libcurl || ! pkg-config --exists libzstd; }; then
  echo "refusing: pkg-config finds no libcurl or libzstd (install libcurl4-openssl-dev and libzstd-dev); ALLOW_NO_CURL_ZSTD=1 overrides"
  exit 8
fi

run() { # name command...
  name="$1"; shift
  echo "== $name: $*" >> "$logs/commands.txt"
  "$@" > "$logs/$name.log" 2>&1
  code=$?
  echo "$name exit $code" | tee -a "$logs/commands.txt"
  [ $code -eq 0 ] || exit $code
}

corpus() {
  out="$base/build/cycle19/c-gateway-wave-pin"
  [ -e "$out" ] && { echo "refusing: $out exists"; exit 5; }
  mkdir -p "$base/build/cycle19" || exit 2
  run corpus-clang-build "$qa" prepare clang-build --repository "$tool" \
    --fluent-bit "$upstream" --revision 66910c10a4d7eafa810b84229cf2dcf7b0f26f97 \
    --output "$out" --clang "$corpus_clang" --clangxx "$corpus_clangxx"
  mkdir -p "$out/fluent-bit-clang-source/build" || exit 2
  cp "$out/fluent-bit-clang-production/compile_commands.json" \
     "$out/fluent-bit-clang-source/build/compile_commands.json" || exit 2
  run corpus-monkey "$qa" prepare monkey --repository "$tool" \
    --fluent-bit "$out/fluent-bit-clang-source" --output "$out/monkey" \
    --clang "$corpus_clang" --clangxx "$corpus_clangxx"
}

providers() {
  out="$base/build/cycle19/provider-packages-wave20"
  [ -e "$out" ] && { echo "refusing: $out exists"; exit 5; }
  cd "$base/tools/tree-3f37cd075" || exit 2
  run providers-wave20 python3 providers/package.py build --output "$out"
}

system() {
  out="$base/private/w45-fb/w46-external-callee-contracts/attempt-1"
  [ -e "$out" ] && { echo "refusing: $out exists"; exit 5; }
  mkdir -p "$(dirname "$out")" || exit 2
  run system-prepare "$qa" prepare --repository "$tool" --fluent-bit "$upstream" \
    --revision 046accf6aded7906f66a1baf0202da349e521736 --output "$out" \
    --clang "$clang" --clangxx "$clangxx"
}

slice() {
  attempt="$base/private/w47-tail/attempt-1"
  [ -e "$attempt/prep" ] && { echo "refusing: $attempt/prep exists"; exit 5; }
  mkdir -p "$attempt" || exit 2
  git -C "$upstream" archive 90978ac6a59e96d19621108f63e115eb4cd1c576 > "$attempt/export.tar" || exit 3
  sha256sum "$attempt/export.tar" | tee -a "$logs/commands.txt"
  synthetic="$attempt/synthetic"
  rm -rf "$synthetic"; mkdir -p "$synthetic" || exit 2
  tar -x -C "$synthetic" -f "$attempt/export.tar" || exit 3
  git -C "$synthetic" init -q || exit 3
  git -C "$synthetic" add -A -f || exit 3
  tree=$(git -C "$synthetic" write-tree)
  echo "synthetic tree $tree" | tee -a "$logs/commands.txt"
  [ "$tree" = 8d1f3cd78a00fcfb4095a39d3d0b3e7eaac80be4 ] || { echo "tree differs from 90978ac6's"; exit 6; }
  GIT_AUTHOR_NAME=quirin-prepare GIT_AUTHOR_EMAIL=prepare@invalid \
  GIT_COMMITTER_NAME=quirin-prepare GIT_COMMITTER_EMAIL=prepare@invalid \
  GIT_AUTHOR_DATE=2026-09-28T00:00:00Z GIT_COMMITTER_DATE=2026-09-28T00:00:00Z \
    git -C "$synthetic" -c commit.gpgsign=false commit -q -m "git archive of fluent-bit 90978ac6" || exit 3
  commit=$(git -C "$synthetic" rev-parse HEAD)
  echo "synthetic commit $commit" | tee -a "$logs/commands.txt"
  run slice-prepare "$qa" prepare --repository "$tool" --fluent-bit "$synthetic" \
    --revision "$commit" --output "$attempt/prep" --clang "$clang" --clangxx "$clangxx"
}

for step in "$@"; do
  case "$step" in
    corpus|providers|system|slice) (cd "$base" && "$step") || exit $? ;;
    *) echo "unknown step $step"; exit 2 ;;
  esac
done
