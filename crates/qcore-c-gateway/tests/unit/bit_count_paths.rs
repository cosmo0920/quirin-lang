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

//! The K2-BUILTIN-BIT-COUNTS remainder (rule 94 amended): the constant-edge
//! evaluator under LP64 and LLP64, the early-exit reading, and their binding
//! to `QCore.BitCountPaths`, over real Clang ASTs.

use serde_json::Value;

use crate::bit_count_paths::{EXIT_VECTORS, ICE_VECTORS, always_exits, constant_at, size_of};
use crate::c_numeric::TargetIntegerModel;
use crate::legacy_c::C11TranslationUnit;
use crate::typed_c_ast::{children, kind};

const LEAN: &str = include_str!("../../../../proof/QCore/BitCountPaths.lean");

fn model(name: &str) -> TargetIntegerModel {
    let long_width = if name == "LLP64" { 32 } else { 64 };
    TargetIntegerModel {
        triple: name.to_owned(),
        char_bit: 8,
        char_signed: true,
        short_width: 16,
        int_width: 32,
        long_width,
        long_long_width: 64,
        pointer_width: 64,
        float_precision: [24, 53, 64],
    }
}

/// The function `g` of a unit Clang reads.
fn function(source: &str) -> Value {
    let unit = C11TranslationUnit {
        source,
        ..C11TranslationUnit::default()
    };
    let ast = crate::typed_c_ast::translation_unit_ast(source, &unit)
        .unwrap_or_else(|error| panic!("{error}\n{source}"));
    children(&ast)
        .iter()
        .find(|node| {
            kind(node) == "FunctionDecl"
                && node["name"].as_str() == Some("g")
                && children(node).iter().any(|c| kind(c) == "CompoundStmt")
        })
        .cloned()
        .expect("g defined")
}

/// The first `IfStmt` of a subtree.
fn first_if(node: &Value) -> Option<&Value> {
    if kind(node) == "IfStmt" {
        return Some(node);
    }
    children(node).iter().find_map(first_if)
}

#[test]
fn the_constant_vectors_hold_under_each_target_and_are_lean_s() {
    for (shape, target, expected) in ICE_VECTORS {
        let source = format!(
            "struct s {{ int a; int b; }}; int g(int x) {{ if ({shape}) return 1; return 0; }}"
        );
        let g = function(&source);
        let condition = &children(first_if(&g).expect("an if"))[0];
        let measured = match constant_at(condition, &model(target)) {
            Some(true) => "true",
            Some(false) => "false",
            None => "none",
        };
        assert_eq!(measured, expected, "{shape} at {target}");
    }
    let rows = ICE_VECTORS
        .iter()
        .map(|(s, t, a)| format!("(\"{s}\", \"{t}\", \"{a}\")"))
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def iceVectors : List (String × String × String) := [{rows}]");
    assert!(LEAN.lines().any(|l| l == line), "no `{line}`");
}

#[test]
fn sizeof_reads_the_target_s_widths_and_nothing_else() {
    let (lp64, llp64) = (model("LP64"), model("LLP64"));
    assert_eq!(size_of(&lp64, "unsigned long"), Some(8));
    assert_eq!(size_of(&llp64, "unsigned long"), Some(4));
    assert_eq!(size_of(&llp64, "unsigned long long"), Some(8));
    assert_eq!(size_of(&llp64, "const char *"), Some(8));
    for other in [
        "_Bool",
        "struct s",
        "char[8]",
        "int (*)(int)",
        "double",
        "enum e",
    ] {
        assert_eq!(size_of(&lp64, other), None, "{other}");
    }
}

#[test]
fn a_condition_that_reads_an_object_or_calls_is_no_constant() {
    for shape in [
        "x",
        "x == 8",
        "sizeof(x) == 4 && x",
        "ext(1) == 0",
        "(x = 0) == 0",
    ] {
        let source = format!("int ext(int); int g(int x) {{ if ({shape}) return 1; return 0; }}");
        let g = function(&source);
        let condition = &children(first_if(&g).expect("an if"))[0];
        assert_eq!(constant_at(condition, &model("LP64")), None, "{shape}");
    }
    // `sizeof(x)` reads no object: it is the type's size.
    let g = function("int g(int x) { if (sizeof(x) == 4) return 1; return 0; }");
    let condition = &children(first_if(&g).expect("an if"))[0];
    assert_eq!(constant_at(condition, &model("LP64")), Some(true));
}

#[test]
fn the_exit_vectors_hold_and_are_lean_s() {
    for (shape, expected) in EXIT_VECTORS {
        let statement = match shape {
            "return" => "return;",
            "continue" => "continue;",
            "break" => "break;",
            "block_ending_continue" => "{ c = c - 1; continue; }",
            "block_ending_inner_loop" => "{ c = c - 1; while (c) continue; }",
            "block_ending_if" => "{ c = 0; if (c) return; }",
            "empty_block" => "{ }",
            _ => "c = 0;",
        };
        let source =
            format!("void g(int c) {{ while (c) {{ if (c > 1) {statement} c = c - 1; }} }}");
        let g = function(&source);
        let then = &children(first_if(&g).expect("an if"))[1];
        assert_eq!(always_exits(then), expected, "{shape}");
    }
    let rows = EXIT_VECTORS
        .iter()
        .map(|(s, x)| format!("(\"{s}\", {x})"))
        .collect::<Vec<_>>()
        .join(", ");
    let line = format!("def exitVectors : List (String × Bool) := [{rows}]");
    assert!(LEAN.lines().any(|l| l == line), "no `{line}`");
}
