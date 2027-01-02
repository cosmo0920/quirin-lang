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

//! Card CG17-FLEXIBLE-EXTENT-UNESTABLISHED (gateway rule 11u): conformance
//! boundary for flexible-array member extent derivation (`flexible_extent` and
//! `layout_report` over Clang's own layout values).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `typedef __SIZE_TYPE__ size_t;`,
//! no plain `long`, no `typedef enum`).

#[path = "support/clang_gap.rs"]
mod clang_gap;

use clang_gap::{clang_available, g};
use qcore_c_gateway::layout_extents::{
    FlexExtent, FlexRefusal, LayoutReport, flexible_extent, layout_report,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;

fn report_with_alloc(source: &str, allocation: Option<u128>) -> LayoutReport {
    layout_report(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "subject",
        &|_| allocation,
    )
    .expect("the flexible-array fixture parses")
}

// ---------------------------------------------------------------------------
// Pure flexible_extent boundary invariants
// ---------------------------------------------------------------------------

#[test]
fn unestablished_size_always_refuses_size_not_established() {
    for (offset, width) in [(0, 1), (4, 1), (4, 4), (8, 8), (16, 0), (0, 0)] {
        assert_eq!(
            flexible_extent(None, offset, width),
            FlexExtent::Refused(FlexRefusal::SizeNotEstablished),
            "unestablished size must refuse with SizeNotEstablished for offset={offset}, width={width}"
        );
    }
}

#[test]
fn zero_width_and_below_member_refuse_fail_closed() {
    for (size, offset) in [(0, 0), (4, 4), (64, 8)] {
        assert_eq!(
            flexible_extent(Some(size), offset, 0),
            FlexExtent::Refused(FlexRefusal::ZeroWidth),
            "zero element width must refuse with ZeroWidth for size={size}, offset={offset}"
        );
    }
    for (size, offset, width) in [(0, 4, 1), (3, 4, 1), (0, 4, 4), (3, 4, 4), (7, 8, 8)] {
        assert_eq!(
            flexible_extent(Some(size), offset, width),
            FlexExtent::Refused(FlexRefusal::BelowMember),
            "size < offsetof(member) must refuse with BelowMember for size={size}, offset={offset}, width={width}"
        );
    }
}

#[test]
fn established_size_at_or_above_offset_satisfies_no_overrun_and_maximality() {
    for (size, offset, width, expected) in [
        (4u128, 4u128, 1u128, 0u128),
        (5, 4, 1, 1),
        (12, 4, 1, 8),
        (64, 4, 1, 60),
        (4, 4, 4, 0),
        (7, 4, 4, 0),
        (8, 4, 4, 1),
        (20, 4, 4, 4),
        (22, 4, 4, 4),
        (35, 4, 4, 7),
    ] {
        let extent = flexible_extent(Some(size), offset, width);
        assert_eq!(extent, FlexExtent::Elements(expected));
        assert_eq!(expected, (size - offset) / width);
        assert!(
            offset + expected * width <= size,
            "admitted count must never overrun allocation: offset={offset}, count={expected}, width={width}, size={size}"
        );
        assert!(
            size < offset + (expected + 1) * width,
            "admitted count must be maximal: offset={offset}, count={expected}, width={width}, size={size}"
        );
    }
}

// ---------------------------------------------------------------------------
// Clang layout_report conformance: struct pkt { int len; unsigned char data[]; };
// ---------------------------------------------------------------------------

const PKT_U8_FORMAL: &str = "\
typedef __SIZE_TYPE__ size_t;
struct pkt { int len; unsigned char data[]; };
unsigned char subject(struct pkt *p, size_t i) {
    return p->data[i];
}
";

const PKT_U8_UNCONTRACTED: &str = "\
typedef __SIZE_TYPE__ size_t;
void *uncontracted_alloc(size_t n);
struct pkt { int len; unsigned char data[]; };
unsigned char subject(size_t n) {
    struct pkt *p = (struct pkt *)uncontracted_alloc(n);
    if (!p) return 0;
    return p->data[0];
}
";

#[test]
fn pkt_u8_flexible_extent_refuses_unestablished_and_below_member_and_admits_established() {
    if !clang_available() {
        return;
    }

    // Formal pointer with unestablished allocation size -> SizeNotEstablished.
    let unestablished = report_with_alloc(PKT_U8_FORMAL, None);
    let [fact] = unestablished.flexible.as_slice() else {
        panic!("expected one flexible-array access in struct pkt: {unestablished:?}");
    };
    assert_eq!(fact.record, "struct pkt");
    assert_eq!(fact.member, "data");
    let offset = fact.offset.expect("Clang reports offsetof(struct pkt, data)");
    let width = fact.width.expect("Clang reports sizeof(unsigned char)");
    assert_eq!((offset, width), (4, 1));
    assert_eq!(
        fact.extent,
        FlexExtent::Refused(FlexRefusal::SizeNotEstablished)
    );

    // Uncontracted allocation with unestablished size -> SizeNotEstablished.
    let uncontracted = report_with_alloc(PKT_U8_UNCONTRACTED, None);
    let [u_fact] = uncontracted.flexible.as_slice() else {
        panic!("expected one flexible-array access in uncontracted alloc: {uncontracted:?}");
    };
    assert_eq!(u_fact.record, "struct pkt");
    assert_eq!(u_fact.member, "data");
    assert_eq!((u_fact.offset, u_fact.width), (Some(offset), Some(width)));
    assert_eq!(
        u_fact.extent,
        FlexExtent::Refused(FlexRefusal::SizeNotEstablished)
    );

    // Size smaller than offsetof(struct pkt, data) -> BelowMember.
    for size in [0u128, 1, offset - 1] {
        let below = report_with_alloc(PKT_U8_FORMAL, Some(size));
        assert_eq!(
            below.flexible[0].extent,
            FlexExtent::Refused(FlexRefusal::BelowMember),
            "size={size} < offset={offset} must refuse with BelowMember"
        );
    }

    // Established size >= offsetof(struct pkt, data) -> exact count with no overrun.
    for size in [offset, offset + 1, offset + 8, offset + 60] {
        let established = report_with_alloc(PKT_U8_FORMAL, Some(size));
        let expected = (size - offset) / width;
        assert_eq!(
            established.flexible[0].extent,
            FlexExtent::Elements(expected),
            "size={size}, offset={offset}, width={width}"
        );
        assert!(offset + expected * width <= size);
        assert!(size < offset + (expected + 1) * width);
    }
}

// ---------------------------------------------------------------------------
// Clang layout_report conformance: struct pkt_i32 { int len; int items[]; };
// ---------------------------------------------------------------------------

const PKT_I32_FORMAL: &str = "\
typedef __SIZE_TYPE__ size_t;
struct pkt_i32 { int len; int items[]; };
int subject(struct pkt_i32 *p, size_t i) {
    return p->items[i];
}
";

#[test]
fn pkt_i32_flexible_extent_refuses_unestablished_and_below_member_and_admits_established() {
    if !clang_available() {
        return;
    }

    // Unestablished allocation size -> SizeNotEstablished.
    let unestablished = report_with_alloc(PKT_I32_FORMAL, None);
    let [fact] = unestablished.flexible.as_slice() else {
        panic!("expected one flexible-array access in struct pkt_i32: {unestablished:?}");
    };
    assert_eq!(fact.record, "struct pkt_i32");
    assert_eq!(fact.member, "items");
    let offset = fact
        .offset
        .expect("Clang reports offsetof(struct pkt_i32, items)");
    let width = fact.width.expect("Clang reports sizeof(int)");
    assert_eq!((offset, width), (4, 4));
    assert_eq!(
        fact.extent,
        FlexExtent::Refused(FlexRefusal::SizeNotEstablished)
    );

    // Size smaller than offsetof(struct pkt_i32, items) -> BelowMember.
    for size in [0u128, 1, offset - 1] {
        let below = report_with_alloc(PKT_I32_FORMAL, Some(size));
        assert_eq!(
            below.flexible[0].extent,
            FlexExtent::Refused(FlexRefusal::BelowMember),
            "size={size} < offset={offset} must refuse with BelowMember"
        );
    }

    // Established size >= offsetof(struct pkt_i32, items) -> exact count (including trailing padding).
    for (size, expected) in [
        (4u128, 0u128),
        (7, 0),
        (8, 1),
        (20, 4),
        (22, 4),
        (35, 7),
    ] {
        let established = report_with_alloc(PKT_I32_FORMAL, Some(size));
        assert_eq!(
            established.flexible[0].extent,
            FlexExtent::Elements(expected),
            "size={size}, offset={offset}, width={width}"
        );
        assert_eq!(expected, (size - offset) / width);
        assert!(offset + expected * width <= size);
        assert!(size < offset + (expected + 1) * width);
    }
}

#[test]
fn custody_remains_separate_from_unestablished_flexible_extent() {
    if !clang_available() {
        return;
    }
    // Scalar reads through a formal flexible-array struct pointer are custody-neutral
    // while layout_report independently refuses the unestablished flexible extent.
    for source in [
        "struct pkt { int len; unsigned char data[]; }; \
         unsigned char subject(struct pkt *p, size_t i) { return p->data[i]; }",
        "struct pkt_i32 { int len; int items[]; }; \
         int subject(struct pkt_i32 *p, size_t i) { return p->items[i]; }",
    ] {
        let run = g(source);
        assert!(
            run.safe(),
            "scalar flexible-array read through formal pointer is custody-neutral: {source}\n{run:?}"
        );
    }
}
