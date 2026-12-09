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

//! The SQLite contract checker built on `quirin-provider-plugin`.
//!
//! For each requested function, verifies:
//! 1. The module digest matches one of [`crate::MODULES`].
//! 2. The contract's parameter types, return type, `requires` clauses, and
//!    `ensures` clauses exactly match the audited vendored SQLite 3.54.1
//!    specification in [`AUDITED`].
//!
//! Returns a `ProposedVerdict::Safe` claim (gated by the host firewall to
//! `Pending` (`plugin-claim-uncertified`)) when all checks pass, and
//! `ProposedVerdict::Unknown` on any mismatch.

use qcore_schemas::plugin::{
    PluginManifest, ProposedVerdict, VerificationRequestV2, VerificationResponseV2,
};
use quirin_provider_plugin::extension::{
    ContractExtensionPlugin, ExtensionCheckOutcome, ExtensionElementSpec,
};

/// The crate name a request's translation unit carries.
pub const CRATE: &str = "quirin-provider-sqlite";

/// One audited SQLite 3.54.1 function contract.
#[derive(Clone, Copy, Debug)]
pub struct AuditedFunction {
    pub function: &'static str,
    pub params: &'static [&'static str],
    pub result: &'static str,
    pub ensures: &'static [&'static str],
    pub source_ref: &'static str,
}

/// Every contracted SQLite 3.54.1 function (21 of 24 called by Fluent Bit;
/// `sqlite3_close`, `sqlite3_open`, `sqlite3_bind_text`, `sqlite3_exec`
/// omitted fail-closed).
pub const AUDITED: &[AuditedFunction] = &[
    AuditedFunction {
        function: "sqlite3_prepare_v2",
        params: &[
            "ptr<mut, u8>",
            "ptr<const, u8>",
            "i32",
            "ptr<mut, ptr<mut, u8>>",
            "ptr<mut, ptr<const, u8>>",
        ],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(db)",
            "ensures normal resource_borrowed(zSql)",
            "ensures normal resource_borrowed(nByte)",
            "ensures normal resource_out(ppStmt, nullable)",
            "ensures normal resource_borrowed(pzTail)",
            "ensures normal resource_out_derived(pzTail, zSql, nullable)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/prepare.c:958-975",
    },
    AuditedFunction {
        function: "sqlite3_finalize",
        params: &["ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_released(pStmt, nullable)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c:105-124",
    },
    AuditedFunction {
        function: "sqlite3_reset",
        params: &["ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c:134-150",
    },
    AuditedFunction {
        function: "sqlite3_clear_bindings",
        params: &["ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c",
    },
    AuditedFunction {
        function: "sqlite3_step",
        params: &["ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c",
    },
    AuditedFunction {
        function: "sqlite3_bind_int64",
        params: &["ptr<mut, u8>", "i32", "i64"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(val)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c",
    },
    AuditedFunction {
        function: "sqlite3_bind_text",
        params: &["ptr<mut, u8>", "i32", "ptr<const, u8>", "i32", "fnptr"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(zData)",
            "ensures normal resource_borrowed(nData)",
            "ensures normal resource_borrowed(xDel)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c:sqlite3_bind_text(SQLITE_STATIC)",
    },
    AuditedFunction {
        function: "sqlite3_bind_int",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_borrowed(val)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c",
    },
    AuditedFunction {
        function: "sqlite3_bind_null",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_borrowed(idx)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c",
    },
    AuditedFunction {
        function: "sqlite3_column_int64",
        params: &["ptr<mut, u8>", "i32"],
        result: "i64",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_borrowed(iCol)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c",
    },
    AuditedFunction {
        function: "sqlite3_column_int",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_borrowed(iCol)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c",
    },
    AuditedFunction {
        function: "sqlite3_column_text",
        params: &["ptr<mut, u8>", "i32"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(pStmt)",
            "ensures normal resource_borrowed(iCol)",
            "ensures normal resource_return_interior(pStmt, nullable)",
        ],
        source_ref: "lib/sqlite/src/vdbeapi.c",
    },
    AuditedFunction {
        function: "sqlite3_changes",
        params: &["ptr<mut, u8>"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(db)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/main.c",
    },
    AuditedFunction {
        function: "sqlite3_errmsg",
        params: &["ptr<mut, u8>"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(db)",
            "ensures normal resource_return_interior(db, nullable)",
        ],
        source_ref: "lib/sqlite/src/main.c",
    },
    AuditedFunction {
        function: "sqlite3_busy_timeout",
        params: &["ptr<mut, u8>", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(db)",
            "ensures normal resource_borrowed(ms)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/main.c",
    },
    AuditedFunction {
        function: "sqlite3_errstr",
        params: &["i32"],
        result: "ptr<const, u8>",
        ensures: &[
            "ensures normal resource_borrowed(rc)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/main.c",
    },
    AuditedFunction {
        function: "sqlite3_last_insert_rowid",
        params: &["ptr<mut, u8>"],
        result: "i64",
        ensures: &[
            "ensures normal resource_borrowed(db)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/main.c",
    },
    AuditedFunction {
        function: "sqlite3_limit",
        params: &["ptr<mut, u8>", "i32", "i32"],
        result: "i32",
        ensures: &[
            "ensures normal resource_borrowed(db)",
            "ensures normal resource_borrowed(id)",
            "ensures normal resource_borrowed(newVal)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/main.c",
    },
    AuditedFunction {
        function: "sqlite3_vfs_find",
        params: &["ptr<const, u8>"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(zVfsName)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/os.c",
    },
    AuditedFunction {
        function: "sqlite3_free",
        params: &["ptr<mut, u8>"],
        result: "unit",
        ensures: &[
            "ensures normal resource_released(p, nullable)",
            "ensures normal resource_return_none()",
        ],
        source_ref: "lib/sqlite/src/malloc.c:391-404",
    },
    AuditedFunction {
        function: "sqlite3_mprintf",
        params: &["ptr<const, u8>"],
        result: "ptr<mut, u8>",
        ensures: &[
            "ensures normal resource_borrowed(zFormat)",
            "ensures normal resource_variadic_data_tail()",
            "ensures normal resource_return_owned(nullable)",
        ],
        source_ref: "lib/sqlite/src/printf.c",
    },
];

/// Parsed `extern fn ... contract { ... };` from one `.qv` module.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declaration {
    pub parameters: Vec<(String, String)>,
    pub result: String,
    pub clauses: Vec<String>,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_comments(module: &str) -> String {
    module
        .lines()
        .map(|line| match line.find("//") {
            Some(pos) => &line[..pos],
            None => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn split_top(list: &str) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, ch) in list.char_indices() {
        match ch {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                pieces.push(&list[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    pieces.push(&list[start..]);
    pieces
}

/// Extract the declaration of `function` from `module`.
#[must_use]
pub fn declaration(module: &str, function: &str) -> Option<Declaration> {
    let text = strip_comments(module);
    let opening = format!("extern fn {function}(");
    let start = text.find(&opening)?;
    let rest = &text[start + opening.len()..];
    let close = rest.find(')')?;
    let parameters = split_top(&rest[..close])
        .into_iter()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (name, ty) = p.split_once(':')?;
            Some((name.trim().to_owned(), collapse(ty)))
        })
        .collect::<Option<Vec<_>>>()?;
    let after = &rest[close + 1..];
    let result = collapse(after.split_once("->")?.1.split("contract").next()?);
    let body_start = after.find('{')?;
    let body_end = after.find("};")?;
    let clauses = after[body_start + 1..body_end]
        .split(';')
        .map(collapse)
        .filter(|c| !c.is_empty())
        .collect();
    Some(Declaration {
        parameters,
        result,
        clauses,
    })
}

fn refuse(function: &str, formula: &str) -> String {
    format!("{function}: {formula} -> #false")
}

/// Check one function declaration against [`AUDITED`].
pub fn check_function(
    module_path: &str,
    module_text: &str,
    function: &str,
) -> Result<String, String> {
    let audited = AUDITED
        .iter()
        .find(|entry| entry.function == function)
        .ok_or_else(|| refuse(function, &format!("{function} in #audited_sqlite")))?;
    let decl = declaration(module_text, function)
        .ok_or_else(|| refuse(function, &format!("{function} in #module({module_path})")))?;
    let param_tys: Vec<&str> = decl.parameters.iter().map(|(_, ty)| ty.as_str()).collect();
    if param_tys != audited.params || decl.result != audited.result {
        return Err(refuse(
            function,
            &format!(
                "#signature(#contract) == ({}) -> {} && #signature(#audited) == ({}) -> {} && #signature(#contract) == #signature(#audited)",
                param_tys.join(", "),
                decl.result,
                audited.params.join(", "),
                audited.result
            ),
        ));
    }
    let requires: Vec<&str> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("requires "))
        .map(String::as_str)
        .collect();
    let expected_requires: &[&str] = if function == "sqlite3_bind_text" {
        &[
            "requires resource_contract_v1",
            "requires resource_literal_argument(xDel, 0)",
        ]
    } else {
        &["requires resource_contract_v1"]
    };
    if requires != expected_requires {
        return Err(refuse(
            function,
            &format!(
                "#requires(#contract) == {{{}}} && #requires(#contract) == {{{}}}",
                requires.join("; "),
                expected_requires.join("; ")
            ),
        ));
    }
    let mut ensures: Vec<String> = decl
        .clauses
        .iter()
        .filter(|c| c.starts_with("ensures "))
        .cloned()
        .collect();
    ensures.sort();
    let mut wanted: Vec<String> = audited.ensures.iter().map(|c| collapse(c)).collect();
    wanted.sort();
    if ensures != wanted {
        return Err(refuse(
            function,
            &format!(
                "#ensures(#contract) == {{{}}} && #ensures(#audited) == {{{}}} && #ensures(#contract) == #ensures(#audited)",
                ensures.join("; "),
                wanted.join("; ")
            ),
        ));
    }
    if decl.clauses.len() != ensures.len() + requires.len() {
        return Err(refuse(
            function,
            "quant all #c in #clauses(#contract): #c in #requires(#contract) | #ensures(#contract)",
        ));
    }
    Ok(format!(
        "{function}: #signature(#contract) == #signature(#audited) && #ensures(#contract) == #ensures(#audited) && #source_ref == \"{}\"",
        audited.source_ref
    ))
}

/// Plugin-side extensible contract implementation for SQLite 3.54.1.
pub struct SqliteExtensionPlugin;

impl ContractExtensionPlugin for SqliteExtensionPlugin {
    fn crate_name(&self) -> &'static str {
        CRATE
    }

    fn extension_namespace(&self) -> &'static str {
        crate::NAMESPACE
    }

    fn lean_theorem_family(&self) -> Option<&'static str> {
        Some("QCore.UserContractWitnessReplay")
    }

    fn elements(&self) -> &'static [ExtensionElementSpec] {
        &[ExtensionElementSpec {
            name: "sqlite.static_destructor_guard",
            description: "SQLite SQLITE_STATIC (xDel == 0) non-owning text binding guard",
            lean_theorem_family: Some("QCore.UserContractWitnessReplay"),
        }]
    }

    fn check(
        &self,
        request: &VerificationRequestV2,
        _manifest: &PluginManifest,
    ) -> Option<ExtensionCheckOutcome> {
        let functions = quirin_provider_plugin::checker::requested_functions(request);
        if functions.is_empty() {
            return None;
        }
        let module = crate::MODULES.iter().find(|(path, text)| {
            request.unit.translation_unit == format!("{CRATE}:{path}")
                && quirin_provider_plugin::sha256_hex(text.as_bytes()) == request.unit.source_digest
        });
        let mut notes = Vec::new();
        let mut discharged = std::collections::BTreeSet::new();
        let mut verdict = ProposedVerdict::Safe;
        match module {
            None => {
                verdict = ProposedVerdict::Unknown;
                notes.push(format!(
                    "{}: #sha256(#unit) == {} && #sha256(#unit) in #built_modules -> #false",
                    request.unit.translation_unit, request.unit.source_digest
                ));
            }
            Some((path, text)) => {
                for function in functions {
                    match check_function(path, text, function) {
                        Ok(note) => {
                            notes.push(note);
                            discharged.insert(function.to_owned());
                        }
                        Err(failure) => {
                            verdict = ProposedVerdict::Unknown;
                            notes.push(failure);
                        }
                    }
                }
            }
        }
        Some(ExtensionCheckOutcome {
            verdict,
            summary: "#checked(#signature, #ensures, #source_ref) && #user_contract_witness".into(),
            notes,
            discharged,
        })
    }
}

/// Answer one evidence-v2 verification request via [`SqliteExtensionPlugin`].
#[must_use]
pub fn answer(
    request: &VerificationRequestV2,
    manifest: &PluginManifest,
) -> Option<VerificationResponseV2> {
    quirin_provider_plugin::extension::answer(&SqliteExtensionPlugin, request, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn module_of(function: &str) -> (&'static str, &'static str) {
        *crate::MODULES
            .iter()
            .find(|(_, text)| text.contains(&format!("extern fn {function}(")))
            .unwrap()
    }

    #[test]
    fn every_audited_sqlite_contract_passes_its_checker() {
        assert_eq!(AUDITED.len(), 21);
        for audited in AUDITED {
            let (path, text) = module_of(audited.function);
            let note =
                check_function(path, text, audited.function).unwrap_or_else(|e| panic!("{e}"));
            assert!(note.contains(audited.source_ref), "{note}");
        }
    }

    #[test]
    fn mutated_clause_refuses_fail_closed() {
        let (path, text) = module_of("sqlite3_finalize");
        let tampered = text.replace(
            "resource_released(pStmt, nullable)",
            "resource_borrowed(pStmt)",
        );
        let err = check_function(path, &tampered, "sqlite3_finalize").unwrap_err();
        assert!(err.ends_with("-> #false"), "{err}");
    }
}
