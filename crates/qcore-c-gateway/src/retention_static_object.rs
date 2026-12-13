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

//! Card **FQ-13** (`RETENTION-FILE-SCOPE-OBJECT-ADDRESS`, gateway rule 12t,
//! amended in place): the Clang declaration a retained `&NAME` actual's name
//! denotes in the calling function, classed for
//! [`crate::retained_by::AddressDeclaration`].
//!
//! The reading is positive: `NAME` is a file-scope object of static storage
//! duration only when the function declares nothing named `NAME` (no formal,
//! no local of any storage class, no block-scope `extern`, no other
//! declaration that could shadow it), names it at least once, and every
//! `DeclRefExpr` naming it refers to a declaration in the unit's set of
//! file-scope static-storage object declarations. Anything else is decided as
//! before. Faithful extraction of the Clang AST is trust boundary 28.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::retained_by::AddressDeclaration;
use crate::typed_c_ast::{children, kind};

/// The class of `name` in `function` (a Clang `FunctionDecl` with its body).
/// `static_objects` and `thread_objects` are the ids of the unit's file-scope
/// object declarations of static and of thread storage duration.
pub(crate) fn address_declaration(
    function: &Value,
    static_objects: &BTreeSet<String>,
    thread_objects: &BTreeSet<String>,
    name: &str,
) -> AddressDeclaration {
    fn walk<'a>(
        node: &'a Value,
        root: bool,
        name: &str,
        declares: &mut bool,
        references: &mut Vec<(&'a str, &'a str)>,
    ) {
        let node_kind = kind(node);
        if !root && node_kind.ends_with("Decl") && node["name"].as_str() == Some(name) {
            *declares = true;
        }
        if node_kind == "DeclRefExpr" && node["referencedDecl"]["name"].as_str() == Some(name) {
            references.push((
                node["referencedDecl"]["kind"].as_str().unwrap_or(""),
                node["referencedDecl"]["id"].as_str().unwrap_or(""),
            ));
        }
        for child in children(node) {
            walk(child, false, name, declares, references);
        }
    }
    let mut declares = false;
    let mut references = Vec::new();
    walk(function, true, name, &mut declares, &mut references);
    if declares {
        return AddressDeclaration::Local;
    }
    if references.is_empty() {
        return AddressDeclaration::Unresolved;
    }
    if references.iter().any(|(kind, _)| *kind != "VarDecl") {
        return AddressDeclaration::NotAnObject;
    }
    if references
        .iter()
        .all(|(_, id)| static_objects.contains(*id))
    {
        AddressDeclaration::FileScopeStatic
    } else if references
        .iter()
        .all(|(_, id)| thread_objects.contains(*id))
    {
        AddressDeclaration::FileScopeThread
    } else {
        AddressDeclaration::Unresolved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn reference(kind: &str, id: &str) -> Value {
        json!({"kind": "DeclRefExpr", "referencedDecl": {"id": id, "kind": kind, "name": "G"}})
    }

    fn function(body: Vec<Value>) -> Value {
        json!({"kind": "FunctionDecl", "name": "f", "inner": [
            {"kind": "CompoundStmt", "inner": body}
        ]})
    }

    fn sets() -> (BTreeSet<String>, BTreeSet<String>) {
        (
            BTreeSet::from(["0x1".to_owned(), "0x2".to_owned()]),
            BTreeSet::from(["0x9".to_owned()]),
        )
    }

    #[test]
    fn only_an_unshadowed_file_scope_static_object_is_static() {
        let (statics, threads) = sets();
        let class = |f: &Value| address_declaration(f, &statics, &threads, "G");
        assert_eq!(
            class(&function(vec![reference("VarDecl", "0x1")])),
            AddressDeclaration::FileScopeStatic
        );
        // Two redeclarations of one file-scope object.
        assert_eq!(
            class(&function(vec![
                reference("VarDecl", "0x1"),
                reference("VarDecl", "0x2")
            ])),
            AddressDeclaration::FileScopeStatic
        );
        assert_eq!(
            class(&function(vec![reference("VarDecl", "0x9")])),
            AddressDeclaration::FileScopeThread
        );
        // A local of the same name anywhere in the function shadows it.
        assert_eq!(
            class(&function(vec![
                json!({"kind": "DeclStmt", "inner": [
                    {"kind": "VarDecl", "id": "0x5", "name": "G", "storageClass": "static"}
                ]}),
                reference("VarDecl", "0x1")
            ])),
            AddressDeclaration::Local
        );
        assert_eq!(
            class(&json!({"kind": "FunctionDecl", "name": "f", "inner": [
                {"kind": "ParmVarDecl", "id": "0x6", "name": "G"},
                {"kind": "CompoundStmt", "inner": [reference("ParmVarDecl", "0x6")]}
            ]})),
            AddressDeclaration::Local
        );
        // A reference to a declaration outside the set (a block-scope
        // object, an unknown id) is not read.
        assert_eq!(
            class(&function(vec![reference("VarDecl", "0x7")])),
            AddressDeclaration::Unresolved
        );
        assert_eq!(
            class(&function(vec![
                reference("VarDecl", "0x1"),
                reference("VarDecl", "0x9")
            ])),
            AddressDeclaration::Unresolved
        );
        assert_eq!(
            class(&function(vec![reference("FunctionDecl", "0x1")])),
            AddressDeclaration::NotAnObject
        );
        assert_eq!(class(&function(vec![])), AddressDeclaration::Unresolved);
    }
}
