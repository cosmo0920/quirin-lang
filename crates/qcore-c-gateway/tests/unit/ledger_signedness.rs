// SPDX-License-Identifier: Apache-2.0
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Card FQ-45 (FB-LEDGER-SIGNEDNESS-SITES): the two backlog signedness sites
//! of Fluent Bit 046accf6, evaluated with the target's own integer
//! conversions and bound to `QCore.LedgerSignedness` by the single-source
//! vectors `tests/vectors/ledger_signedness.vectors.json`.
//!
//! `size_t` and `ssize_t` share one width: 64 bits on LP64 and on LLP64
//! (chunkio's `ssize_t` is `SSIZE_T` there), 32 on a 32-bit target. Rust's
//! `as` conversions between `u64`/`i64` (`u32`/`i32`) are modulo `2^w`, which
//! is how GCC and Clang define C's implementation-defined `size_t -> ssize_t`
//! conversion (trust boundary 28). The checked reading of the pinned C is
//! `docs/reports/fq-45-fb-ledger-signedness-sites/scripts/signedness.py`.

/// `cio_chunk_get_real_size` stored in `sb.c:317`'s `size_t chunk_size`: the
/// backend's `size_t` size through `ssize_t` for the file-system and memory
/// types, `-1` for any other.
fn charge(width: u64, store: &str, size: u64) -> u64 {
    let known = match store {
        "fs" | "mem" => true,
        "unknown" => false,
        other => panic!("unknown StoreType `{other}`"),
    };
    match width {
        64 => {
            let real: i64 = if known { size as i64 } else { -1 };
            real as u64
        }
        32 => {
            let size = u32::try_from(size).expect("a 32-bit size");
            let real: i32 = if known { size as i32 } else { -1 };
            u64::from(real as u32)
        }
        other => panic!("unsupported width {other}"),
    }
}

/// `sb.c:570`: `released_space >= *required_space`, the `ssize_t` converted
/// to `size_t` by the usual arithmetic conversions.
fn breaks(width: u64, required: i128, released: u64) -> bool {
    match width {
        64 => {
            let required = i64::try_from(required).expect("an ssize_t");
            released >= required as u64
        }
        32 => {
            let required = i32::try_from(required).expect("an ssize_t");
            let released = u32::try_from(released).expect("a 32-bit size");
            released >= required as u32
        }
        other => panic!("unsupported width {other}"),
    }
}

/// `sb.c:575`: `*required_space -= released_space`, computed in `size_t` and
/// stored back into the `ssize_t`.
fn remainder(width: u64, required: i128, released: u64) -> i128 {
    match width {
        64 => {
            let required = i64::try_from(required).expect("an ssize_t");
            i128::from((required as u64).wrapping_sub(released) as i64)
        }
        32 => {
            let required = i32::try_from(required).expect("an ssize_t");
            let released = u32::try_from(released).expect("a 32-bit size");
            i128::from((required as u32).wrapping_sub(released) as i32)
        }
        other => panic!("unsupported width {other}"),
    }
}

#[test]
fn ledger_signedness_vectors_match_lean() {
    let file = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/ledger_signedness.vectors.json"
    ));
    assert_eq!(file.lean_module, "QCore.LedgerSignedness");
    let mut harness = file.harness();
    let charges = harness.assert_table(
        "charge",
        |row| charge(row.nat("width"), row.str("store"), row.nat("size")),
        |row| row.expected_nat(),
    );
    assert_eq!(charges.len(), 9);
    let breaks_rows = harness.assert_table(
        "breaks",
        |row| breaks(row.nat("width"), row.int("required"), row.nat("released")),
        |row| row.expected_bool(),
    );
    assert_eq!(breaks_rows.len(), 9);
    let remainders = harness.assert_table(
        "remainder",
        |row| remainder(row.nat("width"), row.int("required"), row.nat("released")),
        |row| row.expected_int(),
    );
    assert_eq!(remainders.len(), 8);
    harness.finish();
}

/// Positive control: an opened chunk's size reaches the ledger unchanged at
/// both widths, including sizes above `SSIZE_MAX`; negative control: the
/// unknown type's `-1` is `SIZE_MAX`, and the `< 0` test on the `size_t`
/// never fires (the comparison is written as C evaluates it).
#[test]
fn store_type_controls() {
    for size in [0, 1, 4096, (1 << 63) - 1, 1 << 63, u64::MAX] {
        for store in ["fs", "mem"] {
            assert_eq!(charge(64, store, size), size);
        }
    }
    for size in [0, 1, 4096, (1 << 31) - 1, 1 << 31, u64::from(u32::MAX)] {
        assert_eq!(charge(32, "mem", size), size);
    }
    assert_eq!(charge(64, "unknown", 4096), u64::MAX);
    assert_eq!(charge(32, "unknown", 4096), u64::from(u32::MAX));
    let chunk_size: u64 = charge(64, "unknown", 0);
    #[allow(clippy::absurd_extreme_comparisons, unused_comparisons)]
    let negative = chunk_size < 0;
    assert!(!negative);
}

/// Positive control: a positive requirement compares and subtracts exactly;
/// negative controls: zero breaks at once, `-1` never breaks below
/// `SIZE_MAX`, and released bytes past `SSIZE_MAX` wrap the remainder.
#[test]
fn release_requirement_controls() {
    for required in [1_i128, 100, i128::from(i64::MAX)] {
        for released in [0_u64, 1, 99, 100, 4096, (1 << 62)] {
            let exact = i128::from(released) >= required;
            assert_eq!(breaks(64, required, released), exact);
            assert_eq!(
                remainder(64, required, released),
                required - i128::from(released)
            );
        }
    }
    assert!(breaks(64, 0, 0));
    assert!(!breaks(64, -1, u64::MAX - 1));
    assert!(breaks(64, -1, u64::MAX));
    assert_eq!(
        remainder(64, 1, (1 << 63) + 2),
        i128::from(i64::MAX),
        "past the physical bound the remainder wraps to a positive value"
    );
}
