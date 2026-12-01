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

//! Card NULL-DEREF-QTT-GROUNDING (USER DECISION 2026-10-11, "Two levels"):
//! the null-dereference property reads only canonical parts, so a declaration
//! written as the shorthand `quant deref #B;`, as its decomposition, or as a
//! mix gives byte-identical null rows (verdict, checks, clause standing,
//! dependencies) on a real Clang AST, and the existence part alone
//! (`quant null-deref #B;`) gives the same null rows as both.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, analyze_null_c11};
use qcore_contract::bounds_contract::load_bounds_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const SOURCE: &str = "\
struct S { int a; struct S *next; };
int take(struct S *s);
int tested(struct S *s) { if (!s) return 0; return s->a; }
int take(struct S *s) { return s->a + (s->next != 0); }
int caller(struct S *s) { if (!s) return 0; return take(s) + take(s->next); }
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn rows(parts: &str) -> Vec<NullFunctionRow> {
    let module = format!(
        "module contract;
extern fn take(s: ptr<mut, u8>) -> i32
contract {{
    requires bounds_contract_v1;
{parts}
}};
extern fn tested(s: ptr<mut, u8>) -> i32
contract {{
    requires bounds_contract_v1;
{tested}
}};
",
        tested = parts
    );
    let bounds = load_bounds_contract_sources(&BTreeMap::from([("parts.qv".to_owned(), module)]))
        .expect("the fixture bounds contracts load");
    let unit = C11TranslationUnit {
        source: SOURCE,
        ..Default::default()
    };
    let functions = ["tested", "take", "caller"]
        .iter()
        .map(|f| (*f).to_owned())
        .collect::<Vec<_>>();
    analyze_null_c11(&unit, &functions, &ResourceContracts::default(), &bounds)
        .unwrap_or_else(|error| panic!("fixture rejected: {error}"))
        .functions
}

fn rendered(rows: &[NullFunctionRow]) -> String {
    serde_json::to_string(rows).expect("rows serialize")
}

#[test]
fn the_shorthand_and_its_decomposition_give_identical_null_rows() {
    if !clang_available() {
        return;
    }
    let shorthand = rows("    quant deref #s;");
    let forms = [
        "    quant null-deref #s;
    quant checks s, Idx #i: #i == 0;
    quant live #s;",
        "    quant live #s;
    quant deref #s;",
        "    quant checks s, Idx #i: #i == 0;
    quant null-deref #s;
    quant deref #s;",
        // The existence part alone: the null property reads nothing else.
        "    quant null-deref #s;",
    ];
    for form in forms {
        assert_eq!(rendered(&rows(form)), rendered(&shorthand), "`{form}`");
    }
    // The standing is the existence part's, on canonical parts: `tested`
    // tests first (stronger than necessary), `take` dereferences first.
    let standing = |row: &NullFunctionRow| {
        row.clause_standing
            .iter()
            .map(|s| s.standing)
            .collect::<Vec<_>>()
    };
    assert_eq!(standing(&shorthand[0]), vec!["stronger-than-necessary"]);
    assert_eq!(standing(&shorthand[1]), vec!["necessary"]);
    // The caller's second actual is possibly null: a candidate, whichever
    // form declared the clause.
    assert_eq!(shorthand[2].verdict, "Unknown", "{shorthand:#?}");
}

/// Card QUANT-LIVE-NULLABLE-OWNER (probe; ATS2 review §3, "Agreement between
/// properties"): a nullable owner stating the liveness part. Callers pass
/// NULL and a live object; the callees dereference on the non-NULL branch
/// (`guarded`), on every path (`raw`) and on the NULL branch
/// (`null_branch`). The probe (`ea6962bf3`) pinned these rows with the gate
/// admitting the declaration; the gate now refuses it, and the rows show that
/// no route read the part either way.
const NULLABLE_OWNER: &str = "\
struct S { int a; };
int raw(struct S *s);
int guarded(struct S *s);
int null_branch(struct S *s);
int raw(struct S *s) { return s->a; }
int guarded(struct S *s) { if (s) return s->a; return 0; }
int null_branch(struct S *s) { if (!s) return s->a; return 0; }
int pass_null(void) { return raw(0) + guarded(0) + null_branch(0); }
int pass_live(void) { struct S x; x.a = 1; return raw(&x) + guarded(&x) + null_branch(&x); }
";

const NULLABLE_OWNER_FUNCTIONS: [&str; 5] =
    ["raw", "guarded", "null_branch", "pass_null", "pass_live"];

fn three_declarations(body: &str) -> String {
    let mut module = String::from("module contract;\n");
    for name in ["raw", "guarded", "null_branch"] {
        module.push_str(&format!(
            "extern fn {name}(s: ptr<mut, u8>) -> i32\ncontract {{\n{body}\n}};\n"
        ));
    }
    module
}

fn nullable_owner_custody() -> ResourceContracts {
    qcore_contract::contract_loader::load_resource_contract_sources(&BTreeMap::from([(
        "owner.qv".to_owned(),
        three_declarations(
            "    requires resource_contract_v1;
    ensures normal resource_owned(s, nullable);
    ensures normal resource_return_none();",
        ),
    )]))
    .expect("the fixture resource contracts load")
}

fn nullable_owner_rows(clauses: Option<&str>) -> Vec<NullFunctionRow> {
    let bounds = match clauses {
        None => qcore_contract::bounds_contract::BoundsContracts::default(),
        Some(clauses) => load_bounds_contract_sources(&BTreeMap::from([(
            "live.qv".to_owned(),
            three_declarations(&format!("    requires bounds_contract_v1;\n{clauses}")),
        )]))
        .expect("the fixture bounds contracts load"),
    };
    let unit = C11TranslationUnit {
        source: NULLABLE_OWNER,
        ..Default::default()
    };
    let functions = NULLABLE_OWNER_FUNCTIONS
        .iter()
        .map(|f| (*f).to_owned())
        .collect::<Vec<_>>();
    analyze_null_c11(&unit, &functions, &nullable_owner_custody(), &bounds)
        .unwrap_or_else(|error| panic!("fixture rejected: {error}"))
        .functions
}

fn verdicts(rows: &[NullFunctionRow]) -> Vec<(String, &'static str)> {
    rows.iter()
        .map(|row| (row.function.clone(), row.verdict))
        .collect()
}

#[test]
fn a_liveness_part_over_a_nullable_owner_moves_no_null_row_and_is_refused() {
    // The gate refuses the declaration set (it ran Clang-free).
    let custody = nullable_owner_custody();
    let error = qcore_contract::deref_parts::check_live_backing(
        &load_bounds_contract_sources(&BTreeMap::from([(
            "live.qv".to_owned(),
            three_declarations("    requires bounds_contract_v1;\n    quant live #s;"),
        )]))
        .expect("loads"),
        &custody,
    )
    .expect_err("a nullable owner does not back the liveness part");
    assert!(error.contains("quant-live-nullable-owner"), "{error}");
    if !clang_available() {
        return;
    }
    let bare = nullable_owner_rows(None);
    let live = nullable_owner_rows(Some("    quant live #s;"));
    // The null property never reads the liveness part: byte-identical rows.
    assert_eq!(rendered(&live), rendered(&bare));
    // No branch is made Safe by the part. `raw` is Safe only under its
    // inferred existence precondition, which the NULL actual violates
    // (`pass_null` is a fixture's validated violation, not an upstream
    // defect); `guarded` dereferences on the non-NULL branch alone; the
    // dereference on the NULL branch stays Unknown.
    assert_eq!(
        verdicts(&live),
        vec![
            ("raw".to_owned(), "Safe"),
            ("guarded".to_owned(), "Safe"),
            ("null_branch".to_owned(), "Unknown"),
            ("pass_null".to_owned(), "Unsafe"),
            ("pass_live".to_owned(), "Safe"),
        ]
    );
    assert!(
        live[0]
            .assumptions
            .iter()
            .all(|a| a.contains("quant null-deref")),
        "{:?}",
        live[0].assumptions
    );
    assert!(live[2].reasons.iter().any(|r| r.contains("reachability")));
}
