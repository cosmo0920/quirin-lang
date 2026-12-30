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

//! Card **OUT-PARAM-ON-RETURN-INIT** (contract specification §C04.13.3):
//! the loader reads `resource_on_return(OP, VALUE, resource_written(p))`
//! total-or-reject, installs it beside the declaration's custody entry, and
//! changes no custody entry.

use std::collections::BTreeMap;

use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::{ResourceContracts, ResourceParameterMode};
use qcore_schemas::relational_post::{RelationOp, ReturnRelation, WrittenOnReturn};

fn load(text: &str) -> Result<ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([(
        "written.qv".to_owned(),
        format!("module contract;\n{text}"),
    )]))
}

fn declaration(result: &str, clauses: &str) -> String {
    format!(
        "extern fn f(r: ptr<mut, u8>, out: ptr<mut, u8>, n: i32) -> {result}
contract {{
    requires resource_contract_v1;
    ensures normal resource_borrowed(r);
    ensures normal resource_borrowed(n);
{clauses}
}};
"
    )
}

#[test]
fn an_unsigned_result_takes_a_non_negative_constant() {
    for result in ["u32", "u64", "usize"] {
        let contracts = load(&declaration(
            result,
            "    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(ne, 0, resource_written(out));
    ensures normal resource_return_none();",
        ))
        .unwrap();
        assert_eq!(
            contracts.written_on_return("f").map(<[_]>::len),
            Some(1),
            "{result}"
        );
    }
}

#[test]
fn a_written_clause_loads_beside_the_plain_entry() {
    let contracts = load(&declaration(
        "i32",
        "    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();",
    ))
    .unwrap();
    assert_eq!(
        contracts.written_on_return("f"),
        Some(
            &[WrittenOnReturn {
                parameter: 1,
                relation: ReturnRelation::new(RelationOp::Eq, 0),
                byte_count_parameter: None,
            }][..]
        )
    );
    let plain = load(&declaration(
        "i32",
        "    ensures normal resource_borrowed(out);
    ensures normal resource_return_none();",
    ))
    .unwrap();
    assert_eq!(
        contracts.functions().get("f"),
        plain.functions().get("f"),
        "the clause states no custody"
    );
    assert!(plain.written_on_return("f").is_none());
    assert_eq!(
        contracts.functions()["f"].parameters[1],
        ResourceParameterMode::Borrowed
    );
}

#[test]
fn a_written_clause_loads_beside_a_custody_disposition() {
    let contracts = load(
        "extern fn g(m: ptr<mut, u8>, b: ptr<mut, ptr<mut, u8>>, n: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(m);
    ensures normal resource_on_return(eq, 0, resource_out(b, nonnull));
    ensures normal resource_on_return(ne, 0, resource_borrowed(b));
    ensures normal resource_borrowed(n);
    ensures normal resource_on_return(eq, 0, resource_written(n));
    ensures normal resource_return_none();
};
",
    )
    .unwrap();
    assert!(contracts.relational_contract("g").is_some());
    assert_eq!(
        contracts.written_on_return("g").map(<[_]>::len),
        Some(1),
        "the write travels with the disposition"
    );
}

#[test]
fn a_written_clause_stands_beside_a_retaining_declaration() {
    // The `cio_chunk_get_content` shape: a derived out slot makes the
    // declaration a retaining one.
    let contracts = load(
        "extern fn get(ch: ptr<mut, u8>, buf: ptr<mut, ptr<mut, u8>>, size: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ch);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(size);
    ensures normal resource_out_derived(buf, ch, nullable);
    ensures normal resource_on_return(eq, 0, resource_written(buf));
    ensures normal resource_on_return(eq, 0, resource_written(size));
    ensures normal resource_return_none();
};
",
    )
    .unwrap();
    assert!(contracts.retaining().contains_key("get"));
    assert_eq!(
        contracts
            .standing_written_on_return("get", 3)
            .map(<[_]>::len),
        Some(2)
    );
    assert_eq!(contracts.standing_written_on_return("get", 2), None);
    let mut withdrawn = contracts.clone();
    withdrawn.withdraw_declaration("get");
    assert_eq!(withdrawn.standing_written_on_return("get", 3), None);
}

#[test]
fn every_unadmitted_written_clause_rejects() {
    for (result, clauses) in [
        // A custody mode other than an unconditional borrow.
        (
            "i32",
            "    ensures normal resource_owned(out, nonnull);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();",
        ),
        // A conditional mode at the written slot.
        (
            "i32",
            "    ensures normal resource_on_return(eq, 0, resource_out(out, nonnull));
    ensures normal resource_on_return(ne, 0, resource_borrowed(out));
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();",
        ),
        // Not a mutable pointer.
        (
            "i32",
            "    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(n));
    ensures normal resource_return_none();",
        ),
        // An unsigned result against a negative constant.
        (
            "u32",
            "    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(ne, -1, resource_written(out));
    ensures normal resource_return_none();",
        ),
        // Twice for one slot.
        (
            "i32",
            "    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_on_return(ge, 0, resource_written(out));
    ensures normal resource_return_none();",
        ),
        // An unknown parameter.
        (
            "i32",
            "    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(q));
    ensures normal resource_return_none();",
        ),
        // Outside `resource_on_return`, every spelling but the bare
        // unconditional `ensures normal resource_written(p)` of §C04.2 (card
        // OUT-PARAM-UNCONDITIONAL-WRITERS, legal since the FQ15 integration;
        // `the_unconditional_form_loads_and_never_beside_the_correlated_one`):
        // as a requirement,
        (
            "i32",
            "    ensures normal resource_borrowed(out);
    requires resource_written(out);
    ensures normal resource_return_none();",
        ),
        // with a second argument,
        (
            "i32",
            "    ensures normal resource_borrowed(out);
    ensures normal resource_written(out, nonnull);
    ensures normal resource_return_none();",
        ),
        // with none,
        (
            "i32",
            "    ensures normal resource_borrowed(out);
    ensures normal resource_written();
    ensures normal resource_return_none();",
        ),
        // and on the same parameter as a return-correlated write.
        (
            "i32",
            "    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_none();",
        ),
        // A malformed predicate.
        (
            "i32",
            "    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out, nonnull));
    ensures normal resource_return_none();",
        ),
    ] {
        assert!(
            load(&declaration(result, clauses)).is_err(),
            "{result}: {clauses}"
        );
    }
}

#[test]
fn a_pointer_result_rejects_the_clause() {
    let text = "extern fn h(out: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(out);
    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_return_owned(nullable);
};
";
    assert!(load(text).is_err());
}

/// FQ15 integration of OUT-PARAM-ON-RETURN-INIT with
/// OUT-PARAM-UNCONDITIONAL-WRITERS: the bare `ensures normal
/// resource_written(p)` (§C04.2) loads into the plain entry's `written` set,
/// leaves the return-correlated table empty, and stands beside a
/// return-correlated write of a *different* parameter; on the same parameter,
/// in either order, the module rejects.
#[test]
fn the_unconditional_form_loads_and_never_beside_the_correlated_one() {
    let loaded = load(&declaration(
        "i32",
        "    ensures normal resource_borrowed(out);
    ensures normal resource_written(out);
    ensures normal resource_return_none();",
    ))
    .expect("the unconditional form loads");
    let entry = loaded.functions().get("f").expect("plain entry");
    assert!(entry.writes_on_every_return(1));
    assert!(
        loaded
            .standing_written_on_return("f", 3)
            .is_none_or(<[_]>::is_empty)
    );

    let both = "extern fn g(a: ptr<mut, u8>, b: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(a);
    ensures normal resource_borrowed(b);
    ensures normal resource_written(a);
    ensures normal resource_on_return(eq, 0, resource_written(b));
    ensures normal resource_return_none();
};
";
    let loaded = load(both).expect("distinct parameters load");
    assert!(
        loaded
            .functions()
            .get("g")
            .expect("entry")
            .writes_on_every_return(0)
    );
    assert_eq!(
        loaded.standing_written_on_return("g", 2),
        Some(
            &[WrittenOnReturn {
                parameter: 1,
                relation: ReturnRelation::new(RelationOp::Eq, 0),
                byte_count_parameter: None,
            }][..]
        )
    );

    for order in [
        "    ensures normal resource_on_return(eq, 0, resource_written(out));
    ensures normal resource_written(out);",
        "    ensures normal resource_written(out);
    ensures normal resource_on_return(ge, 0, resource_written(out));",
    ] {
        let clauses = format!(
            "    ensures normal resource_borrowed(out);
{order}
    ensures normal resource_return_none();"
        );
        let error = load(&declaration("i32", &clauses)).expect_err("same parameter rejects");
        assert!(error.contains("written both"), "{error}");
    }
}

/// Card **RETURN-CORRELATED-WRITE-BYTE-COUNT**: the counted written form
/// `resource_on_return(OP, VALUE, resource_written(buf, count))` records
/// `byte_count_parameter` and rejects invalid count parameters.
#[test]
fn a_counted_written_clause_loads_and_rejects_malformed() {
    let valid = "extern fn pipe_read_all(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(ne, -1, resource_written(buf, count));
    ensures normal resource_return_none();
};
";
    let loaded = load(valid).expect("counted written clause loads");
    assert_eq!(
        loaded.written_on_return("pipe_read_all"),
        Some(
            &[WrittenOnReturn {
                parameter: 1,
                relation: ReturnRelation::new(RelationOp::Ne, -1),
                byte_count_parameter: Some(2),
            }][..]
        )
    );

    for (label, text) in [
        (
            "unknown count parameter",
            "extern fn bad(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(ne, -1, resource_written(buf, missing));
    ensures normal resource_return_none();
};",
        ),
        (
            "count same as buf",
            "extern fn bad(fd: i32, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(fd);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(ne, -1, resource_written(buf, buf));
    ensures normal resource_return_none();
};",
        ),
        (
            "pointer count parameter",
            "extern fn bad(other: ptr<mut, u8>, buf: ptr<mut, u8>, count: usize) -> isize
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(other);
    ensures normal resource_borrowed(buf);
    ensures normal resource_borrowed(count);
    ensures normal resource_on_return(ne, -1, resource_written(buf, other));
    ensures normal resource_return_none();
};",
        ),
    ] {
        assert!(load(text).is_err(), "{label} must reject");
    }
}
