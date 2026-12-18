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

//! Card `CONF-DIAGNOSTIC-GOLDENS`: the code-level diagnostic golden corpus and
//! the §L21 ownership-table check.
//!
//! * `fixtures/diagnostic_goldens/goldens.json` lists one or more inputs per
//!   source-reachable `Q` code. Each case is compiled through the public
//!   driver, and its whole diagnostic vector — code, file, line, column and
//!   message of every diagnostic, the first being the primary one — must equal
//!   the pinned vector byte for byte. Each case also pins the source route the
//!   driver selects for it.
//! * The codes the workspace emits (every `"Qnnn"` literal in the non-test
//!   source of the crates that run semantic passes), the codes the spec §L21
//!   master table allocates, and the bands of the Lean model
//!   `QCore.DiagnosticOwnership` must be one set, with the same owner per code
//!   in the table and the model. An emitted code absent from the table, or a
//!   table code nothing emits, fails.
//! * Every table code is either the primary code of a golden or named in the
//!   manifest's `not_golden` ledger with its reason; never both, never neither.
//!   Every route name of the driver's route table is exercised by a golden or
//!   named in `routes_not_golden`.
//!
//! Setting `QCORE_DIAGNOSTIC_GOLDENS_ACTUAL=<file>` writes the observed
//! vectors there as JSON (a reading aid for a reviewer); it never edits the
//! manifest and the comparison still runs.
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use qcore_compiler::{CompileOptions, FileDiagnostic, SourceFile, compile_files};
use qcore_verification::driver::{selected_source_route, source_route_names};
use serde::{Deserialize, Serialize};

#[path = "../../tests/support/tracked_files.rs"]
mod tracked_files;

#[derive(Deserialize)]
struct Manifest {
    schema: String,
    cases: Vec<Case>,
    not_golden: BTreeMap<String, Exemption>,
    routes_not_golden: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct Exemption {
    class: String,
    reason: String,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    code: String,
    #[serde(default)]
    note: String,
    files: Vec<CaseFile>,
    #[serde(default)]
    options: CaseOptions,
    route: Option<String>,
    expected: Vec<Pinned>,
}

#[derive(Deserialize)]
struct CaseFile {
    path: String,
    fixture: String,
}

#[derive(Default, Deserialize)]
struct CaseOptions {
    entry: Option<String>,
    extern_contracts: Option<BTreeMap<String, String>>,
    native_libraries: Option<BTreeMap<String, String>>,
    native_library_headers: Option<BTreeMap<String, String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Pinned {
    code: String,
    path: String,
    line: usize,
    column: usize,
    message: String,
}

#[derive(Serialize)]
struct Observed {
    id: String,
    route: Option<String>,
    outcome: Vec<Pinned>,
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/diagnostic_goldens")
}

fn manifest() -> Manifest {
    let path = fixtures().join("goldens.json");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let manifest: Manifest =
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert_eq!(manifest.schema, "qcore-diagnostic-goldens/1");
    manifest
}

/// A fixture's text, with CRLF normalised so a Windows checkout reads the
/// bytes the pins were taken from.
fn fixture_text(name: &str) -> String {
    let path = fixtures().join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()))
        .replace("\r\n", "\n")
}

fn fixture_map(map: &Option<BTreeMap<String, String>>) -> Option<BTreeMap<String, String>> {
    map.as_ref().map(|map| {
        map.iter()
            .map(|(path, fixture)| (path.clone(), fixture_text(fixture)))
            .collect()
    })
}

fn pinned(diagnostic: &FileDiagnostic) -> Pinned {
    Pinned {
        code: diagnostic.code.clone(),
        path: diagnostic.location.path.clone(),
        line: diagnostic.location.line,
        column: diagnostic.location.column,
        message: diagnostic.message.clone(),
    }
}

fn observe(case: &Case) -> Observed {
    let files = case
        .files
        .iter()
        .map(|file| SourceFile::new(&file.path, fixture_text(&file.fixture)))
        .collect::<Vec<_>>();
    let options = CompileOptions {
        entry: case.options.entry.clone(),
        extern_contracts: fixture_map(&case.options.extern_contracts),
        native_libraries: fixture_map(&case.options.native_libraries),
        native_library_headers: fixture_map(&case.options.native_library_headers),
    };
    let outcome = match compile_files(&files, &options) {
        Ok(module) => panic!(
            "{}: a golden case was admitted on {:?}; a golden pins a refusal",
            case.id, module.execution_profile
        ),
        Err(diagnostics) => diagnostics.iter().map(pinned).collect(),
    };
    let route = if files.is_empty() {
        None
    } else {
        selected_source_route(&files).map(str::to_owned)
    };
    Observed {
        id: case.id.clone(),
        route,
        outcome,
    }
}

/// Expands one cell of the §L21 band column (`` `Q039`–`Q042`, `Q047` ``)
/// into its codes, band by band.
fn band_cell(cell: &str) -> Vec<Vec<String>> {
    let mut bands = Vec::new();
    for item in cell.split(',') {
        let codes = item
            .split('–')
            .map(|end| end.trim().trim_matches('`'))
            .collect::<Vec<_>>();
        let number = |code: &str| -> Option<u32> {
            let digits = code.strip_prefix('Q')?;
            (digits.len() == 3 && digits.bytes().all(|b| b.is_ascii_digit()))
                .then(|| digits.parse().unwrap())
        };
        let (Some(low), Some(high)) = (number(codes[0]), number(codes[codes.len() - 1])) else {
            continue;
        };
        assert!(codes.len() <= 2 && low <= high, "malformed band `{item}`");
        bands.push((low..=high).map(|n| format!("Q{n:03}")).collect());
    }
    bands
}

/// `code → owning pass` as the spec's §L21 master table allocates it. A row
/// naming two passes (`Usage`, `Ownership`) assigns its bands in order.
fn spec_table() -> BTreeMap<String, String> {
    let text = std::fs::read_to_string(root().join("docs/QCORE_SPEC_r0_3.md")).unwrap();
    let start = text
        .find("### 2. Master Pass Ownership Summary Table")
        .expect("the §L21 master table heading");
    let end = start + text[start..].find("### 3.").expect("the next §L21 section");
    let mut table = BTreeMap::new();
    for line in text[start..end].lines() {
        let cells = line.split('|').map(str::trim).collect::<Vec<_>>();
        if cells.len() < 4 || !cells[1].starts_with("`Q") {
            continue;
        }
        let bands = band_cell(cells[1]);
        if bands.is_empty() {
            continue;
        }
        let passes = cells[2]
            .split(',')
            .map(|pass| pass.trim().trim_matches('`').replace(' ', ""))
            .collect::<Vec<_>>();
        assert!(
            passes.len() == 1 || passes.len() == bands.len(),
            "row `{line}`: {} passes for {} bands",
            passes.len(),
            bands.len()
        );
        for (index, band) in bands.into_iter().enumerate() {
            let pass = &passes[if passes.len() == 1 { 0 } else { index }];
            for code in band {
                let previous = table.insert(code.clone(), pass.clone());
                assert!(previous.is_none(), "{code} is allocated twice in §L21");
            }
        }
    }
    table
}

/// `code → owning pass` as `QCore.DiagnosticOwnership.bands` states it, with
/// the Lean constructor's spelling capitalised to the spec's.
fn lean_table() -> BTreeMap<String, String> {
    let text =
        std::fs::read_to_string(root().join("proof/QCore/DiagnosticOwnership.lean")).unwrap();
    let start = text.find("-- bands:start").expect("bands:start marker");
    let end = text.find("-- bands:end").expect("bands:end marker");
    let mut table = BTreeMap::new();
    for entry in text[start..end].split('⟨').skip(1) {
        let body = &entry[..entry.find('⟩').expect("closed band")];
        let fields = body.split(',').map(str::trim).collect::<Vec<_>>();
        assert_eq!(fields.len(), 3, "band `{body}`");
        let constructor = fields[0].trim_start_matches('.');
        let mut pass = constructor[..1].to_uppercase();
        pass.push_str(&constructor[1..]);
        let (low, high): (u32, u32) = (fields[1].parse().unwrap(), fields[2].parse().unwrap());
        for n in low..=high {
            let previous = table.insert(format!("Q{n:03}"), pass.clone());
            assert!(previous.is_none(), "Q{n:03} is in two Lean bands");
        }
    }
    table
}

/// Drops every `#[cfg(test)]`-gated inline module body, so a code named only
/// by a unit test is not counted as emitted. Braces inside string or char
/// literals are skipped.
fn without_inline_tests(source: &str) -> String {
    let mut output = String::new();
    let mut rest = source;
    while let Some(at) = rest.find("#[cfg(test)]") {
        output.push_str(&rest[..at]);
        let after = &rest[at..];
        let open = after.find('{');
        let semicolon = after.find(';');
        match (open, semicolon) {
            (Some(open), semicolon) if semicolon.is_none_or(|s| open < s) => {
                let mut depth = 0usize;
                let mut end = after.len();
                let mut chars = after[open..].char_indices();
                while let Some((index, ch)) = chars.next() {
                    match ch {
                        '"' => {
                            let mut escaped = false;
                            for (_, inner) in chars.by_ref() {
                                if escaped {
                                    escaped = false;
                                } else if inner == '\\' {
                                    escaped = true;
                                } else if inner == '"' {
                                    break;
                                }
                            }
                        }
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                end = open + index + 1;
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                rest = &after[end..];
            }
            _ => {
                output.push_str("#[cfg(test)]");
                rest = &after["#[cfg(test)]".len()..];
            }
        }
    }
    output.push_str(rest);
    output
}

/// Every `"Qnnn"` literal in the tracked, non-test Rust source of the crates
/// that run semantic passes, with the files naming it.
fn emitted_codes() -> BTreeMap<String, BTreeSet<String>> {
    let mut emitted: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for directory in [
        "crates/qcore-core/src",
        "crates/qcore-frontend/src",
        "crates/qcore-verification/src",
        "compiler/src",
    ] {
        for path in tracked_files::tracked_files(&root().join(directory)) {
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let source = without_inline_tests(&std::fs::read_to_string(&path).unwrap());
            let bytes = source.as_bytes();
            for (at, _) in source.match_indices("\"Q") {
                let code = &bytes[at + 1..(at + 6).min(bytes.len())];
                if code.len() == 5 && code[1..4].iter().all(u8::is_ascii_digit) && code[4] == b'"' {
                    let relative = path.strip_prefix(root()).unwrap_or(&path);
                    emitted
                        .entry(String::from_utf8(code[..4].to_vec()).unwrap())
                        .or_default()
                        .insert(relative.display().to_string().replace('\\', "/"));
                }
            }
        }
    }
    emitted
}

/// The ownership check: emission sites, the spec table and the Lean model
/// name the same codes, and the table and the model the same owners.
#[test]
fn emitted_codes_are_exactly_the_section_l21_table_and_the_lean_model() {
    let table = spec_table();
    let emitted = emitted_codes();
    let unallocated = emitted
        .iter()
        .filter(|(code, _)| !table.contains_key(*code))
        .collect::<Vec<_>>();
    assert!(
        unallocated.is_empty(),
        "emitted codes absent from the spec §L21 ownership table: {unallocated:?}"
    );
    let unemitted = table
        .keys()
        .filter(|code| !emitted.contains_key(*code))
        .collect::<Vec<_>>();
    assert!(
        unemitted.is_empty(),
        "§L21 table codes that no emission site names: {unemitted:?}"
    );
    assert_eq!(table.len(), 167, "the §L21 table's code count");
    assert_eq!(
        lean_table(),
        table,
        "QCore.DiagnosticOwnership.bands and the spec §L21 table disagree"
    );
}

/// The parsers above refuse what they must: a code outside every band is not
/// in the table, a code named only by an inline unit-test module is not
/// counted as emitted, and a `;`-terminated `#[cfg(test)] mod tests;` keeps
/// the code after it.
#[test]
fn the_table_and_emission_readers_fail_closed() {
    let table = spec_table();
    for unowned in ["Q101", "Q301", "Q402", "Q704", "Q712"] {
        assert!(!table.contains_key(unowned), "{unowned}");
    }
    let source = "fn a() -> &'static str { \"Q020\" }\n#[cfg(test)]\nmod tests {\n    fn b() -> &'static str { \"}\" ; \"Q999\" }\n}\n#[cfg(test)]\n#[path = \"x.rs\"]\nmod more;\nfn c() -> &'static str { \"Q021\" }\n";
    let kept = without_inline_tests(source);
    assert!(
        kept.contains("\"Q020\"") && kept.contains("\"Q021\""),
        "{kept}"
    );
    assert!(!kept.contains("Q999"), "{kept}");
    assert_eq!(band_cell("`Q039`–`Q042`, `Q047`").concat().len(), 5);
    assert!(band_cell("`QP001`–`QP016`").is_empty());
}

/// Every golden reproduces its pinned diagnostic vector and route.
#[test]
fn every_golden_reproduces_its_pinned_code_message_and_span() {
    let manifest = manifest();
    let mut observed = Vec::new();
    let mut failures = Vec::new();
    let mut ids = BTreeSet::new();
    for case in &manifest.cases {
        assert!(ids.insert(case.id.clone()), "duplicate case id {}", case.id);
        let seen = observe(case);
        if seen.outcome != case.expected {
            failures.push(format!(
                "{}: pinned {:#?}\nobserved {:#?}",
                case.id, case.expected, seen.outcome
            ));
        }
        if seen.route != case.route {
            failures.push(format!(
                "{}: pinned route {:?}, observed {:?}",
                case.id, case.route, seen.route
            ));
        }
        match case.expected.first() {
            Some(primary) if primary.code == case.code => {}
            other => failures.push(format!(
                "{}: the case names {} but its primary diagnostic is {other:?}",
                case.id, case.code
            )),
        }
        observed.push(seen);
    }
    if let Ok(path) = std::env::var("QCORE_DIAGNOSTIC_GOLDENS_ACTUAL") {
        std::fs::write(&path, serde_json::to_string_pretty(&observed).unwrap()).unwrap();
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

/// Every table code is golden-covered or exempted with a reason, never both;
/// every route is exercised or exempted; V03's four `Q500`-only rows are
/// pinned.
#[test]
fn every_table_code_and_route_is_golden_or_named_as_exempt() {
    let manifest = manifest();
    let table = spec_table();
    let covered = manifest
        .cases
        .iter()
        .map(|case| case.code.clone())
        .collect::<BTreeSet<_>>();
    for code in &covered {
        assert!(table.contains_key(code), "golden for unallocated {code}");
        assert!(
            !manifest.not_golden.contains_key(code),
            "{code} is both golden and exempt"
        );
    }
    for (code, exemption) in &manifest.not_golden {
        assert!(table.contains_key(code), "exemption for unallocated {code}");
        assert!(
            ["backstop", "open"].contains(&exemption.class.as_str()),
            "{code}: class {}",
            exemption.class
        );
        assert!(!exemption.reason.trim().is_empty(), "{code}: no reason");
    }
    let unaccounted = table
        .keys()
        .filter(|code| !covered.contains(*code) && !manifest.not_golden.contains_key(*code))
        .collect::<Vec<_>>();
    assert!(
        unaccounted.is_empty(),
        "table codes neither golden nor exempt: {unaccounted:?}"
    );
    let routes = source_route_names();
    let exercised = manifest
        .cases
        .iter()
        .filter_map(|case| case.route.clone())
        .collect::<BTreeSet<_>>();
    for route in &routes {
        assert!(
            exercised.contains(*route) != manifest.routes_not_golden.contains_key(*route),
            "route `{route}` must be exactly one of exercised or exempt"
        );
    }
    for route in manifest.routes_not_golden.keys() {
        assert!(routes.contains(&route.as_str()), "unknown route `{route}`");
    }
    let v03 = manifest
        .cases
        .iter()
        .filter(|case| case.id.starts_with("V03-"))
        .map(|case| case.note.as_str())
        .collect::<Vec<_>>();
    for row in ["Q500-1", "Q500-2", "Q500-3", "Q500-4"] {
        assert!(
            v03.iter().any(|note| note.starts_with(row)),
            "V03 row {row} has no golden"
        );
    }
}
