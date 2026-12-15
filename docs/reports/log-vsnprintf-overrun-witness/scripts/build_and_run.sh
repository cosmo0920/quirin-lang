#!/bin/sh
# Build and run the native witness for LOG-VSNPRINTF-OVERRUN-WITNESS.
#
# Compiles the real, unmodified cmt_log.c / ctr_log.c from a pinned Fluent Bit
# checkout against their real headers, under ASan, and runs four scenarios:
#   cmt overrun, cmt control, ctr overrun, ctr control.
#
# Nothing here is committed as a build product: BUILD_DIR must live outside the
# repo tree you commit (e.g. under private/). Source and build products are
# kept apart.
#
# Usage:
#   build_and_run.sh <fluent-bit-checkout> <pin> <work-dir>
#
#   <fluent-bit-checkout>  read-only git checkout of fluent-bit (git archive only)
#   <pin>                  commit to pin (e.g. 26af7778b)
#   <work-dir>             scratch dir for extracted source + build products
#
# Requires clang with -fsanitize=address on PATH.
set -eu

FB=${1:?fluent-bit checkout}
PIN=${2:?pin}
WORK=${3:?work dir}

HARNESS_DIR=$(CDPATH= cd "$(dirname "$0")/../harness" && pwd)
SRC="$WORK/src"
BUILD="$WORK/build"
CC=${CC:-clang}

mkdir -p "$BUILD"

# --- 1. Extract the pinned library sources (read-only; git archive only). -----
if [ ! -f "$SRC/lib/cmetrics/src/cmt_log.c" ]; then
    rm -rf "$SRC"
    mkdir -p "$SRC"
    ( cd "$FB" && git archive "$PIN" lib/cfl lib/cmetrics lib/ctraces ) | tar -x -C "$SRC"
fi

CFL_V_MAJOR=1; CFL_V_MINOR=1; CFL_V_PATCH=0; CFL_V_STR=1.1.0
CMT_V_MAJOR=2; CMT_V_MINOR=3; CMT_V_PATCH=2; CMT_V_STR=2.3.2
CTR_V_MAJOR=0; CTR_V_MINOR=8; CTR_V_PATCH=1; CTR_V_STR=0.8.1

# --- 2. Generate the config headers CMake would generate from *.in. -----------
gen_version () {
    # $1 dir  $2 prefix  $3 major $4 minor $5 patch $6 str
    cat > "$1/${2}_version.h" <<EOF
#ifndef $(echo "$2" | tr a-z A-Z)_VERSION_H
#define $(echo "$2" | tr a-z A-Z)_VERSION_H
#define STR_HELPER(s) #s
#define STR(s) STR_HELPER(s)
#define $(echo "$2" | tr a-z A-Z)_VERSION_MAJOR $3
#define $(echo "$2" | tr a-z A-Z)_VERSION_MINOR $4
#define $(echo "$2" | tr a-z A-Z)_VERSION_PATCH $5
#define $(echo "$2" | tr a-z A-Z)_VERSION_STR "$6"
#endif
EOF
    cat > "$1/${2}_info.h" <<EOF
#ifndef $(echo "$2" | tr a-z A-Z)_INFO_H
#define $(echo "$2" | tr a-z A-Z)_INFO_H
#define $(echo "$2" | tr a-z A-Z)_SOURCE_DIR "witness"
#endif
EOF
}

gen_version "$SRC/lib/cfl/include/cfl"            cfl "$CFL_V_MAJOR" "$CFL_V_MINOR" "$CFL_V_PATCH" "$CFL_V_STR"
gen_version "$SRC/lib/cmetrics/include/cmetrics"  cmt "$CMT_V_MAJOR" "$CMT_V_MINOR" "$CMT_V_PATCH" "$CMT_V_STR"
gen_version "$SRC/lib/ctraces/include/ctraces"    ctr "$CTR_V_MAJOR" "$CTR_V_MINOR" "$CTR_V_PATCH" "$CTR_V_STR"

# --- 3. Compile flags: real build definitions + ASan. -------------------------
ASAN="-fsanitize=address -fno-omit-frame-pointer -O0 -g"
CFL_INC="-I$SRC/lib/cfl/include -I$SRC/lib/cfl/lib/xxhash"
CMT_INC="-I$SRC/lib/cmetrics/include"
CTR_INC="-I$SRC/lib/ctraces/include -I$SRC/lib/ctraces/lib/mpack/src"

# shellcheck disable=SC2086
build_one () {
    # $1 name  $2 harness.c  $3 log.c  $4 extra-defs  $5 includes
    $CC $ASAN $5 $4 \
        "$2" "$3" \
        -o "$BUILD/$1"
}

build_one cmt_witness \
    "$HARNESS_DIR/cmt_log_overrun_witness.c" \
    "$SRC/lib/cmetrics/src/cmt_log.c" \
    "-D__CMT_FILENAME__=__FILE__" \
    "$CMT_INC $CFL_INC"

build_one ctr_witness \
    "$HARNESS_DIR/ctr_log_overrun_witness.c" \
    "$SRC/lib/ctraces/src/ctr_log.c" \
    "-D__CTR_FILENAME__=__FILE__" \
    "$CTR_INC $CFL_INC"

# --- 4. Run the four scenarios; capture output and exit codes. -----------------
export ASAN_OPTIONS="abort_on_error=0:exitcode=99:detect_leaks=0"

run_one () {
    # $1 bin  $2 mode
    out="$BUILD/$1.$2.log"
    set +e
    "$BUILD/$1" "$2" > "$out" 2>&1
    code=$?
    set -e
    echo "=== $1 $2 : exit $code ==="
    cat "$out"
    echo "(exit $code) -> $out"
    echo
}

run_one cmt_witness overrun
run_one cmt_witness control
run_one ctr_witness overrun
run_one ctr_witness control

echo "pin: $(cd "$FB" && git rev-parse "$PIN")"
echo "compiler: $($CC --version | head -1)"
