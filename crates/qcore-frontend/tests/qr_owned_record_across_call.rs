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

//! Conformance suite for card `W48-QR-OWNED-RECORD-ACROSS-CALL`:
//! a `.qr` record holding an owned `bytes` field (directly or transitively
//! inside a nested record) must be refused fail-closed when crossing a `.qr`
//! call (as a parameter or return value) so the owned `bytes` handle is never
//! silently duplicated or dropped, while plain scalar records crossing a `.qr`
//! call and single-function local owned-field records succeed.

use qcore_core::scalar_calls;
use qcore_core::std_buffer;
use qcore_frontend::frontend::{SemanticPass, elaborate_source, parse_source_program};
use qcore_frontend::source_resource_calls;
use qcore_frontend::source_scalar_calls;
use qcore_frontend::source_std_buffer;

// =================================================== Negative fail-closed controls

#[test]
fn passing_owned_bytes_record_across_scalar_call_refuses_fail_closed() {
    let source = "\
#import std.fmt;
#import std.io;

type Packet { tag: i32, buf: bytes }

fn consume(p: Packet) -> i32 {
    return p.tag;
}

fn main() -> unit effects { io } {
    return;
}
";
    let parsed = parse_source_program(source).expect("parse");
    let diag = source_scalar_calls::lower(&parsed)
        .err()
        .expect("passing a record with an owned `bytes` field must refuse fail-closed");
    assert_eq!(diag.code, "Q020");
    assert_eq!(diag.pass, SemanticPass::OrdinaryTypes);
    assert!(
        diag.message.contains("W48-QR-OWNED-RECORD-ACROSS-CALL"),
        "expected card id in diagnostic: {}",
        diag.message
    );
    assert!(
        diag.message.contains("Packet.buf"),
        "expected field name in diagnostic: {}",
        diag.message
    );
}

#[test]
fn returning_owned_bytes_record_from_scalar_call_refuses_fail_closed() {
    let source = "\
#import std.fmt;
#import std.io;

type Holder { buf: bytes }

fn make() -> Holder {
    return make();
}

fn main() -> unit effects { io } {
    return;
}
";
    let parsed = parse_source_program(source).expect("parse");
    let diag = source_scalar_calls::lower(&parsed)
        .err()
        .expect("returning a record with an owned `bytes` field must refuse fail-closed");
    assert_eq!(diag.code, "Q020");
    assert_eq!(diag.pass, SemanticPass::OrdinaryTypes);
    assert!(
        diag.message.contains("W48-QR-OWNED-RECORD-ACROSS-CALL"),
        "expected card id in diagnostic: {}",
        diag.message
    );
    assert!(
        diag.message.contains("Holder.buf"),
        "expected field name in diagnostic: {}",
        diag.message
    );
}

#[test]
fn nested_owned_bytes_record_across_scalar_call_refuses_fail_closed() {
    let source = "\
#import std.fmt;
#import std.io;

type Inner { buf: bytes }
type Outer { id: i32, inner: Inner }

fn take_outer(o: Outer) -> i32 {
    return o.id;
}

fn main() -> unit effects { io } {
    return;
}
";
    let parsed = parse_source_program(source).expect("parse");
    let diag = source_scalar_calls::lower(&parsed)
        .err()
        .expect("nested record holding an owned `bytes` field must refuse fail-closed");
    assert_eq!(diag.code, "Q020");
    assert_eq!(diag.pass, SemanticPass::OrdinaryTypes);
    assert!(
        diag.message.contains("W48-QR-OWNED-RECORD-ACROSS-CALL"),
        "expected card id in diagnostic: {}",
        diag.message
    );
    assert!(
        diag.message.contains("Inner.buf"),
        "expected nested owned field name in diagnostic: {}",
        diag.message
    );
}

#[test]
fn owned_bytes_record_parameters_and_returns_on_resource_calls_refuse_fail_closed() {
    let param_cases = [
        "p: Packet",
        "p: own<Packet> use one",
        "p: borrow<Packet>",
        "p: lend<Packet>",
    ];
    for param in param_cases {
        let source = format!(
            "\
#import std.buffer;

type Packet {{ tag: i32, buf: bytes }}

fn helper({param}) -> i32 {{
    return 1;
}}

fn main() -> unit {{
    return;
}}
"
        );
        let parsed = parse_source_program(&source).expect("parse");
        let diags = source_resource_calls::lower(&parsed, "main")
            .err()
            .unwrap_or_else(|| {
                panic!("resource-calls route must refuse record parameter `{param}`")
            });
        assert!(
            diags
                .iter()
                .any(|d| d.code == "Q020" && d.pass == SemanticPass::OrdinaryTypes),
            "expected Q020 OrdinaryTypes for `{param}`, got: {diags:?}"
        );
    }

    for ret_ty in ["Packet", "own<Packet>"] {
        let source = format!(
            "\
#import std.buffer;

type Packet {{ tag: i32, buf: bytes }}

fn make() -> {ret_ty} {{
    return 0;
}}

fn main() -> unit {{
    return;
}}
"
        );
        let parsed = parse_source_program(&source).expect("parse");
        let diags = source_resource_calls::lower(&parsed, "main")
            .err()
            .unwrap_or_else(|| panic!("resource-calls route must refuse record return `{ret_ty}`"));
        assert!(
            diags
                .iter()
                .any(|d| d.code == "Q020" && d.pass == SemanticPass::OrdinaryTypes),
            "expected Q020 OrdinaryTypes for return `{ret_ty}`, got: {diags:?}"
        );
    }
}

#[test]
fn owned_bytes_record_crossing_call_on_buffer_route_refuses_fail_closed() {
    // Helper function constructing an owned-field record outside the entry.
    let helper_record = "\
#import std.buffer;

type Packet { tag: i32, buf: bytes }

fn helper() -> unit effects { alloc } {
    let b = bytes(4);
    let p = Packet { tag: 1, buf: b };
    drop p;
    return;
}

fn main() -> unit effects { alloc } {
    let b = bytes(4);
    let p = Packet { tag: 2, buf: b };
    drop p;
    return;
}
";
    let parsed = parse_source_program(helper_record).expect("parse");
    let typed = elaborate_source(&parsed).expect("elaborate");
    let diags = source_std_buffer::lower_source_buffer(&parsed, &typed, "main")
        .err()
        .expect("buffer route must refuse non-entry helper holding an owned-field record");
    assert!(
        diags
            .iter()
            .any(|d| d.code == "Q051" && d.pass == SemanticPass::StandardBuffer),
        "expected Q051 StandardBuffer, got: {diags:?}"
    );

    // Entry function attempting to pass an owned-field record to a helper call.
    let entry_call = "\
#import std.buffer;

type Packet { tag: i32, buf: bytes }

fn consume(p: Packet) -> unit {
    return;
}

fn main() -> unit effects { alloc } {
    let b = bytes(4);
    let p = Packet { tag: 2, buf: b };
    consume(p);
    return;
}
";
    let parsed = parse_source_program(entry_call).expect("parse");
    let typed = elaborate_source(&parsed).expect("elaborate");
    let diags = source_std_buffer::lower_source_buffer(&parsed, &typed, "main")
        .err()
        .expect("buffer route must refuse passing an owned-field record to a call");
    assert!(
        diags
            .iter()
            .any(|d| d.code == "Q051" && d.pass == SemanticPass::StandardBuffer),
        "expected Q051 StandardBuffer, got: {diags:?}"
    );

    // Entry function declaring a record parameter.
    let entry_param = "\
#import std.buffer;

type Packet { tag: i32, buf: bytes }

fn main(p: Packet) -> unit {
    return;
}
";
    let parsed = parse_source_program(entry_param).expect("parse");
    let typed = elaborate_source(&parsed).expect("elaborate");
    let diags = source_std_buffer::lower_source_buffer(&parsed, &typed, "main")
        .err()
        .expect("buffer route must refuse an entry taking an owned-field record parameter");
    assert!(
        diags
            .iter()
            .any(|d| d.code == "Q051" && d.pass == SemanticPass::StandardBuffer),
        "expected Q051 StandardBuffer, got: {diags:?}"
    );
}

// =================================================== Positive controls

#[test]
fn plain_scalar_record_passes_and_returns_across_scalar_call() {
    let source = "\
type Point { x: i32, y: i32 }
type Pair { lo: Point, hi: Point }

fn make_point(x: i32, y: i32) -> Point {
    return Point { y: y, x: x };
}

fn span_x(p: Pair) -> i32 {
    return p.hi.x - p.lo.x;
}

fn main() -> i32 {
    let p = Pair { lo: make_point(2, 3), hi: make_point(11, 20) };
    return span_x(p);
}
";
    let parsed = parse_source_program(source).expect("parse");
    let lowered = source_scalar_calls::lower(&parsed)
        .expect("plain scalar records must cross scalar calls by value");
    let entry = lowered
        .names
        .iter()
        .position(|name| name == "main")
        .expect("main entry");
    let checked = scalar_calls::check(lowered.program).expect("scalar_calls check");
    let observation = checked.observe_admitted(entry).expect("observe main");
    assert_eq!(observation.value, Some(9));
}

#[test]
fn owned_bytes_record_local_single_function_admitted_on_buffer_route() {
    let source = "\
#import std.buffer;
#import std.fmt;
#import std.io;

type Frame { tag: i32, buf: bytes }

fn main() -> unit effects { io, alloc, mut } {
    let b = bytes(4);
    b[0] = 42;
    let f = Frame { tag: 7, buf: b };
    let t = f.tag;
    t |> print dec;
    drop f;
    return;
}
";
    let parsed = parse_source_program(source).expect("parse");
    let typed = elaborate_source(&parsed).expect("elaborate");
    let lowered = source_std_buffer::lower_source_buffer(&parsed, &typed, "main")
        .expect("single-function local owned-field record must lower on buffer route");
    std_buffer::check_buffer_program(&lowered.program)
        .expect("single-function local owned-field record must check cleanly");
}
