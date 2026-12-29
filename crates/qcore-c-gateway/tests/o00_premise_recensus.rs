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

//! Card CONF-20 (CONF-O00-RECENSUS): card O00's 38-row constructor-to-caller
//! premise inventory, re-censused at `ee7b6e8ae` and held to the tree.
//!
//! O00's own `docs/reports/remaining-o00/premises.json` is a frozen archive
//! (evidence rule 21), so the re-census is published beside it as
//! `docs/reports/conf-20-conf-o00-recensus/premises-recensus.json`. Each row
//! keeps O00's premise text verbatim, carries its current class (`assumed`,
//! `checked`, `modeled`, `not_modeled`), the evidence the class rests on and,
//! where the premise has a statement on the O04 byte-verbatim regions, the
//! gateway's measured outcome at that statement. The eleven blockers
//! O00-B01..B11 are marked closed or open with their discharging cards or
//! their open trackers.
//!
//! This suite makes the census a checked record rather than prose:
//!
//! * the rows are O00's rows, in order, with O00's recorded status, and the
//!   published tally is recomputed from them;
//! * every cited declaration, clause, test function, rule, report and code
//!   string resolves in the tree, so a contract edit or a renamed test that
//!   would change a row's basis fails here and forces a re-census;
//! * every tracker a row or blocker names is an open follow-up, or is
//!   registered by this card's own amendments;
//! * every recorded gateway site is re-measured on the byte-verbatim regions
//!   under the two named premise sets and must reproduce its exact diagnostic
//!   list, and both functions' whole diagnostic vectors are verdict-locked.
//!
//! Nothing here analyses production or promotes anything. A site reading
//! `admitted` says only that the statement carries no diagnostic on the
//! fixture under the named premises; both functions stay `Unknown`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CSourceInput, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use serde_json::Value;

#[path = "support/text.rs"]
mod text;
use text::{normalize_newlines, strip_licence_notice};
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const RECENSUS: &str =
    include_str!("../../../docs/reports/conf-20-conf-o00-recensus/premises-recensus.json");
const AMENDMENTS: &str =
    include_str!("../../../docs/reports/conf-20-conf-o00-recensus/integration-amendments.json");
const O00: &str = include_str!("../../../docs/reports/remaining-o00/premises.json");

const HELPERS: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/input_chunk_helpers.qv"
);
const TIME: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/time.qv");
const RESIDENCY: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/chunk_residency.qv");
const LOGGING: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/logging.qv");
const CHUNK_NAME: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/input_chunk_name.qv"
);
const ROUTES_MASK: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/routes_mask.qv"
);
const PUBLICATION: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/hash_table_publication.qv"
);
const OPEN_CLOSE: &str = include_str!(
    "../../../providers/qcore-provider-chunkio/contracts/chunkio/resource_open_close.qv"
);
/// The production intrusive-list declarations the `production-lists` premise
/// set substitutes for the borrowed-only fixture text.
const INTRUSIVE_LIST: &str =
    include_str!("../../../providers/qcore-provider-libevent/contracts/monkey/intrusive_list.qv");
/// The backend constructors `cio_chunk_open` calls, which the
/// `production-backends` premise set adds.
const CIO_FILE: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/cio_file.qv");
const CIO_MEMFS: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/cio_memfs.qv");

/// The O04 byte-verbatim regions and the earlier cards' fixture premise sets,
/// all byte-unchanged (the same files `neighbours.rs` reads).
const PRELUDE: &str = include_str!("fixtures/o04/prelude.c");
const STORAGE_INPUT: &str = include_str!("fixtures/o04/flb_storage_input.h.txt");
const CALLER: &str = include_str!("fixtures/o04/flb_input_chunk_create.c.txt");
const CONSTRUCTOR: &str = include_str!("fixtures/o04/cio_chunk_open.c.txt");
const PATH_CONTRACTS: &str = include_str!("fixtures/contracts/o04_path.qv");
const B08_CALLEES: &str = include_str!("fixtures/contracts/o04_b08_callees.qr");
const OTHER_CALLEES: &str = include_str!("fixtures/contracts/hash_contracts_callees.qr");

const CLASSES: [&str; 4] = ["assumed", "checked", "modeled", "not_modeled"];
const PREMISE_SETS: [&str; 3] = ["neighbours", "production-lists", "production-backends"];
const FUNCTIONS: [&str; 2] = ["cio_chunk_open", "flb_input_chunk_create"];

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read_tracked(path: &str) -> String {
    std::fs::read_to_string(repository_root().join(path))
        .unwrap_or_else(|error| panic!("cited file `{path}` does not read: {error}"))
}

fn census() -> Value {
    serde_json::from_str(RECENSUS).expect("the re-census is JSON")
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap_or_else(|| panic!("expected an array, found {value}"))
        .iter()
        .map(|item| item.as_str().expect("a string").to_owned())
        .collect()
}

fn text_of<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key]
        .as_str()
        .unwrap_or_else(|| panic!("`{key}` is not a string in {value}"))
}

fn load(name: &str, source: &str) -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(name.to_owned(), source.to_owned())]))
        .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CONF-20 test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        }
        | UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        other => panic!("expected an analyzable summary: {other:?}"),
    }
}

fn function<'a>(summary: &'a LegacyProgramSummary, name: &str) -> &'a LegacyFunctionSummary {
    summary
        .functions
        .get(name)
        .unwrap_or_else(|| panic!("missing function `{name}`"))
}

fn declarations_of(module: &str) -> String {
    let normalized = normalize_newlines(module);
    let module = strip_licence_notice(&normalized);
    let header = "module contract;\n";
    assert!(
        module.starts_with(header),
        "a production contract module must declare `module contract;`"
    );
    module[header.len()..].to_owned()
}

/// One declaration of a production module, cut out by its signature prefix.
fn declaration_of(module: &str, signature: &str) -> String {
    let text = normalize_newlines(module);
    let start = text
        .find(signature)
        .unwrap_or_else(|| panic!("the module no longer declares `{signature}`"));
    let end = text[start..]
        .find("};\n")
        .map(|offset| start + offset + 3)
        .expect("a declaration ends with `};`");
    text[start..end].to_owned()
}

// --------------------------------------------------------------------------
// The byte-verbatim path and NEIGHBOURS' premise set, as `neighbours.rs` builds
// them (copied, not shared: that suite's pins stay its own)
// --------------------------------------------------------------------------

/// The upstream logging macros, reproduced verbatim from card PROD-CONTRACTS'
/// own test so the real-source leg preprocesses to exactly the production
/// shape.
const MACRO_PRELUDE: &str = "\
/* Card PROD-CONTRACTS: what the call sites actually reach. */\n\
int flb_log_check(int level);\n\
void flb_log_print(int level, const char *file, int line, const char *format, ...);\n\
#define flb_error(fmt, ...) \\\n\
    if (flb_log_check(1)) \\\n\
        flb_log_print(1, ((void *) 0), 0, fmt, ##__VA_ARGS__)\n\
#define flb_trace(fmt, ...) \\\n\
    if (flb_log_check(5)) \\\n\
        flb_log_print(5, __FILE__, __LINE__, fmt, ##__VA_ARGS__)\n\
void flb_errno(void);\n";

fn expanded_prelude() -> String {
    let original = "/* Deliberately uncontracted: the logging and errno expansions. */\n\
void flb_error(const char *format, ...);\n\
void flb_trace(const char *format, ...);\n\
void flb_errno(void);\n";
    let prelude = normalize_newlines(PRELUDE);
    assert!(
        prelude.contains(original),
        "the o04 prelude no longer carries the logging prototypes the macros replace"
    );
    prelude.replace(original, MACRO_PRELUDE)
}

fn real_source() -> String {
    format!(
        "{}\n{STORAGE_INPUT}\n{CONSTRUCTOR}\n{CALLER}\n",
        expanded_prelude()
    )
}

/// One fixture declaration, cut out by name so the PRODUCTION module supplies
/// it instead. The loader rejects a duplicate function contract, so this is how
/// a fixture premise is replaced by production text rather than shadowed by it.
fn without_declaration(text: &str, signature: &str) -> String {
    let start = text
        .find(signature)
        .unwrap_or_else(|| panic!("the fixture no longer declares `{signature}`"));
    let end = text[start..]
        .find("};\n")
        .map(|offset| start + offset + 3)
        .expect("a declaration ends with `};`");
    format!("{}{}", &text[..start], &text[end..])
}

/// The six fixture premises NEIGHBOURS replaced with production text.
const REPLACED: [&str; 6] = [
    "extern fn cio_chunk_is_up(",
    "extern fn cio_chunk_up_force(",
    "extern fn cio_chunk_down(",
    "extern fn generate_chunk_name(",
    "extern fn input_chunk_write_header(",
    "extern fn flb_time_now(",
];

/// NEIGHBOURS' premise set: production text where NEIGHBOURS, PROD-CONTRACTS
/// and HASH-CONTRACTS supplied it, fixture premises for everything else.
fn real_contracts() -> String {
    let mut path = normalize_newlines(PATH_CONTRACTS);
    // PROD-CONTRACTS already takes these two from production modules.
    for signature in [
        "extern fn flb_routes_mask_set_by_tag(",
        "extern fn cio_chunk_open(",
        "extern fn cio_chunk_close(",
    ] {
        path = without_declaration(&path, signature);
    }
    for signature in &REPLACED[..5] {
        path = without_declaration(&path, signature);
    }
    let b08 = without_declaration(&normalize_newlines(B08_CALLEES), REPLACED[5]);
    normalize_newlines(
        &(format!(
        "{path}\n{b08}\n{OTHER_CALLEES}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        declarations_of(LOGGING),
        declarations_of(CHUNK_NAME),
        declarations_of(ROUTES_MASK),
        declarations_of(PUBLICATION),
        declarations_of(HELPERS),
        declarations_of(TIME),
        declarations_of(RESIDENCY),
    )
    // The ChunkIO constructor/destructor pair also comes from production.
    + "\n"
        + &declarations_of(OPEN_CLOSE)),
    )
}

fn analyze_real(source: &str, contracts: &str) -> UnrestrictedLegacyResult {
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
            // The pinned 185-unit compatibility route's own declared input
            // identity (card G02). The expanded `flb_trace` carries `__FILE__`,
            // which an anonymous text must refuse; this is the same declared
            // assumption the production route makes, not a bypass of it.
            input: CSourceInput::HistoricalStdin,
            ..Default::default()
        },
        "flb_input_chunk_create",
        &load("conf20_recensus.qv", contracts),
    )
    .unwrap_or_else(|error| panic!("real-source fixture rejected by Clang: {error:?}"))
}

/// The `production-lists` premise set: NEIGHBOURS' set with `mk_list_add`
/// and `mk_list_del` taken from the production intrusive-list module. The
/// production `msgpack_packer_init` is deliberately NOT substituted: the
/// reduced fixture prelude declares its callback as `void *`, so the production
/// `fnptr` declaration is withdrawn there (abi-parameter-type-disagreement),
/// which would measure the prelude, not the premise.
fn production_list_contracts() -> String {
    let mut text = real_contracts();
    for signature in ["extern fn mk_list_add(", "extern fn mk_list_del("] {
        if text.contains(signature) {
            text = without_declaration(&text, signature);
        }
        text.push('\n');
        text.push_str(&declaration_of(INTRUSIVE_LIST, signature));
    }
    text
}

/// The `production-backends` premise set: `production-lists` with the
/// production `cio_file_open` and `cio_memfs_open` (card
/// O00-CHUNK-BACKEND-CONSTRUCTORS). `cio_file_open` publishes its result in
/// `ch->backend` (rule 126), so its call is decided over the caller's body.
fn production_backend_contracts() -> String {
    let mut text = production_list_contracts();
    for (module, signature) in [
        (CIO_FILE, "extern fn cio_file_open("),
        (CIO_MEMFS, "extern fn cio_memfs_open("),
    ] {
        text.push('\n');
        text.push_str(&declaration_of(module, signature));
    }
    text
}

fn premise_set(name: &str) -> String {
    match name {
        "neighbours" => real_contracts(),
        "production-lists" => production_list_contracts(),
        "production-backends" => production_backend_contracts(),
        other => panic!("unknown premise set `{other}`"),
    }
}

fn render(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::Leak { acquisition_line } => {
            format!("leak: acquired line {acquisition_line}")
        }
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias: {variable}"),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported: {description}"),
        other => format!("{other:?}"),
    }
}

/// Per premise set, per function: status and every (line, rendered) diagnostic.
type Measured = BTreeMap<(String, String), (String, Vec<(usize, String)>)>;

fn measure() -> Measured {
    let source = real_source();
    let mut measured = Measured::new();
    for set in PREMISE_SETS {
        let result = analyze_real(&source, &premise_set(set));
        for name in FUNCTIONS {
            let summary = function(program(&result), name);
            let mut diagnostics: Vec<(usize, String)> = summary
                .diagnostics
                .iter()
                .map(|diagnostic| (diagnostic.line, render(&diagnostic.kind)))
                .collect();
            diagnostics.sort();
            measured.insert(
                (set.to_owned(), name.to_owned()),
                (format!("{:?}", summary.status), diagnostics),
            );
        }
    }
    measured
}

// --------------------------------------------------------------------------
// The record
// --------------------------------------------------------------------------

/// The re-census covers exactly O00's 38 rows and 11 blockers, in O00's order,
/// keeps each premise's text and O00's recorded status verbatim, uses only the
/// four classes, and its published tally is the one its rows give.
#[test]
fn the_recensus_is_o00s_inventory_with_a_derived_tally() {
    let census = census();
    let o00: Value = serde_json::from_str(O00).expect("O00's inventory is JSON");
    assert_eq!(
        text_of(&census, "revision"),
        "ee7b6e8aeaa1a07937b816c5fb757b0b1ed09f12"
    );
    let rows = census["rows"].as_array().expect("rows");
    let ledger = o00["premise_ledger"].as_array().expect("O00 ledger");
    assert_eq!(rows.len(), 38);
    assert_eq!(rows.len(), ledger.len());
    for (row, old) in rows.iter().zip(ledger) {
        let id = text_of(row, "id");
        assert_eq!(id, text_of(old, "id"), "row order differs from O00");
        assert_eq!(text_of(row, "premise"), text_of(old, "premise"), "{id}");
        assert_eq!(text_of(row, "identity"), text_of(old, "identity"), "{id}");
        assert_eq!(
            text_of(&row["o00"], "status"),
            text_of(old, "status"),
            "{id}"
        );
        assert_eq!(
            text_of(&row["o00"], "origin"),
            text_of(old, "origin"),
            "{id}"
        );
        assert!(
            CLASSES.contains(&text_of(row, "class")),
            "{id}: class `{}` is outside the census vocabulary",
            row["class"]
        );
        assert!(!text_of(row, "basis").is_empty(), "{id}: no basis");
    }
    let mut tally = BTreeMap::new();
    for row in rows {
        *tally
            .entry(text_of(row, "class").to_owned())
            .or_insert(0u64) += 1;
    }
    for class in CLASSES {
        assert_eq!(
            census["tally"]["by_class"][class].as_u64().unwrap_or(0),
            tally.get(class).copied().unwrap_or(0),
            "the published `{class}` tally is not the rows' tally"
        );
    }
    assert_eq!(census["tally"]["total"].as_u64(), Some(38));
    assert_eq!(
        census["tally"]["o00_by_status"], o00["ledger_summary"]["by_status"],
        "O00's own tally is carried verbatim"
    );

    let blockers = census["blockers"].as_array().expect("blockers");
    let old_blockers = o00["blockers"].as_array().expect("O00 blockers");
    assert_eq!(blockers.len(), 11);
    for (blocker, old) in blockers.iter().zip(old_blockers) {
        let id = text_of(blocker, "id");
        assert_eq!(id, text_of(old, "id"));
        assert_eq!(text_of(blocker, "title"), text_of(old, "title"), "{id}");
        match text_of(blocker, "status") {
            "closed" => assert!(
                !strings(&blocker["closed_by"]).is_empty(),
                "{id}: a closed blocker names the card that closed it"
            ),
            "open" => assert!(
                !strings(&blocker["trackers"]).is_empty(),
                "{id}: an open blocker names its open tracker"
            ),
            other => panic!("{id}: status `{other}` is neither closed nor open"),
        }
        for row in strings(&blocker["rows"]) {
            assert!(
                rows.iter().any(|candidate| text_of(candidate, "id") == row),
                "{id}: names unknown row {row}"
            );
        }
    }
}

/// A class is never asserted without its ground: a `checked` row states its
/// bound or rests on an admitted site; an `assumed` or `modeled` row cites at
/// least one declaration or code string; a `not_modeled` row names an open
/// tracker or says which boundary it is.
#[test]
fn every_class_carries_its_ground() {
    let census = census();
    for row in census["rows"].as_array().expect("rows") {
        let id = text_of(row, "id");
        let evidence = row["evidence"].as_array().expect("evidence");
        let sites = row["gateway_sites"].as_array().expect("sites");
        let trackers = strings(&row["trackers"]);
        let note = row["note"].as_str().unwrap_or("");
        match text_of(row, "class") {
            "checked" => assert!(
                note.starts_with("bound:")
                    || sites
                        .iter()
                        .any(|site| text_of(site, "outcome") == "admitted"),
                "{id}: a checked row states its bound or an admitted site"
            ),
            "assumed" | "modeled" => assert!(
                evidence
                    .iter()
                    .any(|item| { matches!(text_of(item, "kind"), "declaration" | "code") }),
                "{id}: an assumed or modeled row cites the text that states it"
            ),
            "not_modeled" => assert!(
                !trackers.is_empty() || note.contains("boundary") || note.contains("follows"),
                "{id}: a not-modeled row names its tracker or its boundary"
            ),
            other => panic!("{id}: unknown class {other}"),
        }
    }
}

/// Every cited declaration (with every clause quoted), test function, rule,
/// report and code string resolves in the tree. A contract edit that drops a
/// quoted clause, or a renamed test, fails here: the row's basis moved and
/// the census must be redone, not left to drift.
#[test]
fn every_cited_evidence_resolves_in_the_tree() {
    let census = census();
    let mut resolved = 0usize;
    for row in census["rows"].as_array().expect("rows") {
        let id = text_of(row, "id");
        for item in row["evidence"].as_array().expect("evidence") {
            match text_of(item, "kind") {
                "declaration" => {
                    let module = normalize_newlines(&read_tracked(text_of(item, "module")));
                    let function = text_of(item, "function");
                    assert!(
                        module.contains(&format!("extern fn {function}(")),
                        "{id}: `{}` no longer declares `{function}`",
                        item["module"]
                    );
                    for clause in strings(&item["clauses"]) {
                        assert!(
                            module.contains(&clause),
                            "{id}: `{}` no longer states `{clause}`",
                            item["module"]
                        );
                    }
                }
                "test" => {
                    let reference = text_of(item, "ref");
                    let (path, name) = reference
                        .split_once("::")
                        .unwrap_or_else(|| panic!("{id}: malformed test reference {reference}"));
                    assert!(
                        read_tracked(path).contains(&format!("fn {name}(")),
                        "{id}: test `{reference}` is gone"
                    );
                }
                "report" | "rule" => {
                    let path = text_of(item, "ref");
                    assert!(
                        repository_root().join(path).is_file(),
                        "{id}: `{path}` is gone"
                    );
                }
                "code" => {
                    let path = text_of(item, "path");
                    assert!(
                        normalize_newlines(&read_tracked(path)).contains(text_of(item, "contains")),
                        "{id}: `{path}` no longer contains the cited text"
                    );
                }
                other => panic!("{id}: unknown evidence kind `{other}`"),
            }
            resolved += 1;
        }
    }
    assert!(resolved > 38, "the census cites less than one item per row");
}

/// Every tracker a row or blocker names is an open follow-up of the
/// acceptance matrix, or is registered by this card's own amendments (until
/// the integrator applies them). A tracker retired later makes this fail: the
/// row it carried must then be re-censused.
#[test]
fn every_tracker_is_open_or_registered_here() {
    let matrix: Value =
        serde_json::from_str(&read_tracked("docs/reviews/r0_3/acceptance_matrix.json"))
            .expect("the acceptance matrix is JSON");
    let mut open: BTreeSet<String> = matrix["named_followups"]
        .as_array()
        .expect("named_followups")
        .iter()
        .map(|entry| text_of(entry, "id").to_owned())
        .collect();
    let amendments: Value = serde_json::from_str(AMENDMENTS).expect("amendments are JSON");
    for entry in amendments["ledger"].as_array().expect("ledger") {
        match text_of(entry, "operation") {
            "register" => {
                open.insert(text_of(entry, "id").to_owned());
            }
            "retire" => {
                open.remove(text_of(entry, "id"));
            }
            _ => {}
        }
    }
    let census = census();
    let named = census["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .chain(census["blockers"].as_array().expect("blockers"))
        .flat_map(|item| strings(&item["trackers"]))
        .collect::<BTreeSet<_>>();
    assert!(!named.is_empty());
    for tracker in named {
        assert!(
            open.contains(&tracker),
            "tracker `{tracker}` is not an open follow-up: re-census the rows it carried"
        );
    }
}

// --------------------------------------------------------------------------
// The measurement
// --------------------------------------------------------------------------

/// Every recorded gateway site reproduces its exact diagnostic list on the
/// byte-verbatim regions under each premise set it names: `admitted` is the
/// empty list, `refused` the recorded one. Both functions stay `Unknown`.
#[test]
fn every_gateway_site_measures_as_recorded() {
    if !clang_available() {
        return;
    }
    let measured = measure();
    for ((set, name), (status, _)) in &measured {
        assert_eq!(status, "Unknown", "{set}/{name} must stay Unknown");
    }
    let census = census();
    let mut checked = 0usize;
    for row in census["rows"].as_array().expect("rows") {
        let id = text_of(row, "id");
        for site in row["gateway_sites"].as_array().expect("sites") {
            let name = text_of(site, "function");
            let line = site["line"].as_u64().expect("line") as usize;
            let expected = strings(&site["diagnostics"]);
            match text_of(site, "outcome") {
                "admitted" => assert!(expected.is_empty(), "{id}: admitted with diagnostics"),
                "refused" => assert!(!expected.is_empty(), "{id}: refused without a diagnostic"),
                other => panic!("{id}: unknown outcome {other}"),
            }
            for set in strings(&site["premise_sets"]) {
                let (_, diagnostics) = &measured[&(set.clone(), name.to_owned())];
                let mut observed: Vec<String> = diagnostics
                    .iter()
                    .filter(|(at, _)| *at == line)
                    .map(|(_, text)| text.clone())
                    .collect();
                observed.sort();
                let mut expected = expected.clone();
                expected.sort();
                assert_eq!(
                    observed, expected,
                    "{id}: {name} line {line} under `{set}` moved; re-census the row"
                );
                checked += 1;
            }
        }
    }
    assert!(
        checked >= 40,
        "only {checked} site measurements were checked"
    );
}

/// Both functions' whole diagnostic vectors under both premise sets, verdict
/// locked (user decision 3), so a move anywhere on the path - not only at a
/// recorded site - is seen at `sync`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let source = real_source();
    let mut session = verdict_lock::VerdictLockSession::new("o00_premise_recensus");
    for ((set, name), (status, diagnostics)) in measure() {
        let contracts = premise_set(&set);
        session.record(
            format!("{set}/{name}"),
            "flb_input_chunk_create",
            format!("conf20-{set}"),
            verdict_lock::canonical_lf_sha256(&contracts),
            &source,
            status,
            diagnostics
                .into_iter()
                .map(|(line, text)| format!("{line}:{text}"))
                .collect(),
        );
    }
    assert_eq!(session.len(), 6);
    session.verify_or_emit(include_str!("locks/o00_premise_recensus.verdicts.lock"));
}

// --------------------------------------------------------------------------
// B04: what the published result of `cio_file_open` prevents
// --------------------------------------------------------------------------

/// The production declaration without its published result (and without the
/// log callback, whose record the controls do not define): the text that would
/// hide B04. Only the controls below load it.
fn unpublished(declaration: &str) -> String {
    let kept = declaration
        .lines()
        .filter(|line| {
            !line.contains("resource_result_published(")
                && !line.contains("resource_callback_member_invoked(")
        })
        .collect::<Vec<_>>();
    assert_eq!(
        kept.len() + 2,
        declaration.lines().count(),
        "the declaration states one published result and one callback"
    );
    kept.join("\n") + "\n"
}

const BACKEND_TYPES: &str = "\
struct cio_ctx;\nstruct cio_stream;\n\
struct cio_file { int fd; };\n\
struct cio_chunk { void *backend; };\n\
struct cio_file *cio_file_open(struct cio_ctx *ctx, struct cio_stream *st, struct cio_chunk *ch, \
int flags, __SIZE_TYPE__ size, int *err);\n\
void k_free(void *p);\nvoid k_close(struct cio_chunk *ch);\n";

const BACKEND_RELEASES: &str = "\
extern fn k_free(p: ptr<mut, u8>) -> unit\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_released(p, nullable);\n    ensures normal resource_return_none();\n};\n\
extern fn k_close(ch: ptr<mut, u8>) -> unit\ncontract {\n    requires resource_contract_v1;\n    \
ensures normal resource_borrowed(ch);\n    ensures normal resource_return_none();\n};\n";

/// Reads the freed `cio_file` through `ch->backend` after a NULL result.
const READS_BACKEND_AFTER_NULL: &str = "\
int w(struct cio_ctx *ctx, struct cio_stream *st, struct cio_chunk *ch, int *err) {\n\
    struct cio_file *cf;\n    struct cio_file *old;\n\
    cf = cio_file_open(ctx, st, ch, 0, 0, err);\n\
    if (!cf) { old = ch->backend; return old->fd; }\n\
    k_free(cf);\n    return 0;\n}\n";
/// Frees the result and then closes the chunk, whose `backend` is the result.
const RELEASES_BACKEND_TWICE: &str = "\
int w(struct cio_ctx *ctx, struct cio_stream *st, struct cio_chunk *ch, int *err) {\n\
    struct cio_file *cf;\n\
    cf = cio_file_open(ctx, st, ch, 0, 0, err);\n\
    if (!cf) { return -1; }\n\
    k_free(cf);\n    k_close(ch);\n    return 0;\n}\n";

/// The dangling `ch->backend` is not hidden: without the published result, a
/// caller that reads the freed object through `ch->backend`, and one that frees
/// the object twice, are both `Safe`. The production declaration refuses the
/// call, so neither is, and the reason names the callee and the member.
#[test]
fn the_published_result_does_not_hide_the_dangling_backend() {
    if !clang_available() {
        return;
    }
    let declaration = declaration_of(CIO_FILE, "extern fn cio_file_open(");
    let module = |open: &str| {
        load(
            "o00_backend.qv",
            &format!("module contract;\n\n{open}{BACKEND_RELEASES}"),
        )
    };
    let stated = module(&declaration);
    assert!(stated.pending_review().is_empty());
    assert!(!stated.functions().contains_key("cio_file_open"));
    let published = stated.retaining()["cio_file_open"]
        .published_result
        .as_ref()
        .expect("the declaration states its published result");
    assert_eq!(published.parameter, 2);
    assert_eq!(
        (published.tag.as_str(), published.field.as_str()),
        ("cio_chunk", "backend")
    );
    assert_eq!(published.closers, ["cio_file_close", "cio_memfs_close"]);
    // As a callback candidate the declaration is not composed: rule 126 reads
    // a direct call's own function only.
    let composable = qcore_c_gateway::candidate_composition::composable;
    let mut declared = stated.retaining()["cio_file_open"].clone();
    assert!(!composable(&declared));
    declared.published_result = None;
    assert!(composable(&declared));
    let hidden = module(&unpublished(&declaration));
    for body in [READS_BACKEND_AFTER_NULL, RELEASES_BACKEND_TWICE] {
        let status = |contracts: &ResourceContracts| {
            let source = format!("{BACKEND_TYPES}{body}");
            let result = analyze_unrestricted_c11(
                &C11TranslationUnit {
                    source: &source,
                    ..Default::default()
                },
                "w",
                contracts,
            )
            .unwrap_or_else(|error| panic!("the control is rejected by Clang: {error:?}"));
            let row = function(program(&result), "w").clone();
            let reasons: Vec<String> = row.diagnostics.iter().map(|d| render(&d.kind)).collect();
            (row.status, reasons)
        };
        assert_eq!(
            status(&hidden),
            (AnalysisStatus::Safe, Vec::new()),
            "the text without the clause no longer hides the violation: {body}"
        );
        let (verdict, reasons) = status(&stated);
        assert_ne!(verdict, AnalysisStatus::Safe, "{body}");
        assert_eq!(
            reasons.first().map(String::as_str),
            Some(
                "unsupported: call to `cio_file_open`: its result is also held by \
                 `cio_chunk.backend`, which a null result leaves invalid: the parameter's object \
                 is not named by a local of this function (published-result-undecided)"
            ),
            "{reasons:?}\n{body}"
        );
    }
}

/// Rule 126 admits the pinned caller itself. `cio_chunk_open`'s bytes, with the
/// production declaration less its log callback (whose stores the fixture does
/// not hold), carry no diagnostic at the call: the null edge releases the chunk
/// unread, and the live edge stores the result into the member.
#[test]
fn the_pinned_caller_handles_the_published_result() {
    if !clang_available() {
        return;
    }
    let callback = "    ensures normal resource_callback_member_invoked(ctx, cio_options.log_cb, \
                    ctx, _, _, _, _);\n";
    let contracts = production_backend_contracts();
    assert_eq!(contracts.matches(callback).count(), 1);
    let result = analyze_real(&real_source(), &contracts.replace(callback, ""));
    let caller = function(program(&result), "cio_chunk_open");
    assert_eq!(caller.status, AnalysisStatus::Unknown);
    let at_the_call = caller
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.line == 170)
        .collect::<Vec<_>>();
    assert!(at_the_call.is_empty(), "{at_the_call:?}");
}

const CLOSER_TYPES: &str = "\
struct cio_file { int fd; };\n\
struct cio_memfs { int fd; };\n\
struct cio_chunk { void *backend; };\n\
void cio_file_close(struct cio_chunk *ch, int delete);\n\
void cio_memfs_close(struct cio_chunk *ch);\n";

const BORROWED_ONLY_CLOSERS: &str = "\
module contract;\n\
extern fn cio_file_close(ch: ptr<mut, u8>, delete: i32) -> unit\ncontract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(ch);\n\
    ensures normal resource_borrowed(delete);\n\
    ensures normal resource_return_none();\n\
};\n\
extern fn cio_memfs_close(ch: ptr<mut, u8>) -> unit\ncontract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(ch);\n\
    ensures normal resource_return_none();\n\
};\n";

/// Closes `ch->backend` twice through `cio_file_close`.
const FILE_CLOSES_TWICE: &str = "\
int w(struct cio_chunk *ch) {\n\
    cio_file_close(ch, 0);\n\
    cio_file_close(ch, 0);\n\
    return 0;\n\
}\n";

/// Reads `ch->backend` after `cio_file_close` freed it without clearing the member.
const FILE_READS_BACKEND_AFTER_CLOSE: &str = "\
int w(struct cio_chunk *ch) {\n\
    struct cio_file *cf;\n\
    cio_file_close(ch, 0);\n\
    cf = ch->backend;\n\
    return cf->fd;\n\
}\n";

/// Closes `ch->backend` twice through `cio_memfs_close`.
const MEMFS_CLOSES_TWICE: &str = "\
int w(struct cio_chunk *ch) {\n\
    cio_memfs_close(ch);\n\
    cio_memfs_close(ch);\n\
    return 0;\n\
}\n";

/// Reads `ch->backend` after `cio_memfs_close` freed it without clearing the member.
const MEMFS_READS_BACKEND_AFTER_CLOSE: &str = "\
int w(struct cio_chunk *ch) {\n\
    struct cio_memfs *mf;\n\
    cio_memfs_close(ch);\n\
    mf = ch->backend;\n\
    return mf->fd;\n\
}\n";

/// Card O00-BACKEND-CLOSER-CUSTODY: `cio_file_close` and `cio_memfs_close`
/// free `ch->backend` without clearing it. Under plain `resource_borrowed(ch)`,
/// both a double close and a post-close read of `ch->backend` are `Safe`. The
/// production declarations hold both closers for review, so every such caller
/// is `Pending` (`awaiting-human-review`), never `Safe`.
#[test]
fn the_backend_closers_do_not_hide_double_close_or_post_close_backend_read() {
    if !clang_available() {
        return;
    }
    let file_close = declaration_of(CIO_FILE, "extern fn cio_file_close(");
    let memfs_close = declaration_of(CIO_MEMFS, "extern fn cio_memfs_close(");
    let held = load(
        "o00_backend_closers.qv",
        &format!("module contract;\n\n{file_close}\n{memfs_close}"),
    );
    for closer in ["cio_file_close", "cio_memfs_close"] {
        assert!(
            held.pending_review().contains_key(closer),
            "{closer} must be held in pending_review"
        );
        assert!(
            !held.functions().contains_key(closer),
            "{closer} must not appear in the plain function map"
        );
        assert!(
            !held.retaining().contains_key(closer),
            "{closer} must not appear in the retaining map"
        );
    }
    let unguarded = load("o00_backend_closers_borrowed.qv", BORROWED_ONLY_CLOSERS);
    for (closer, body, expected_status) in [
        ("cio_file_close", FILE_CLOSES_TWICE, AnalysisStatus::Pending),
        (
            "cio_file_close",
            FILE_READS_BACKEND_AFTER_CLOSE,
            AnalysisStatus::Unknown,
        ),
        (
            "cio_memfs_close",
            MEMFS_CLOSES_TWICE,
            AnalysisStatus::Pending,
        ),
        (
            "cio_memfs_close",
            MEMFS_READS_BACKEND_AFTER_CLOSE,
            AnalysisStatus::Unknown,
        ),
    ] {
        let status = |contracts: &ResourceContracts| {
            let source = format!("{CLOSER_TYPES}{body}");
            let result = analyze_unrestricted_c11(
                &C11TranslationUnit {
                    source: &source,
                    ..Default::default()
                },
                "w",
                contracts,
            )
            .unwrap_or_else(|error| panic!("the control is rejected by Clang: {error:?}"));
            let row = function(program(&result), "w").clone();
            let reasons: Vec<String> = row.diagnostics.iter().map(|d| render(&d.kind)).collect();
            (row.status, reasons)
        };
        assert_eq!(
            status(&unguarded),
            (AnalysisStatus::Safe, Vec::new()),
            "plain resource_borrowed(ch) no longer hides the violation for {closer}: {body}"
        );
        let (verdict, reasons) = status(&held);
        assert_eq!(
            verdict, expected_status,
            "held {closer} must not certify Safe: {reasons:?}\n{body}"
        );
        assert!(
            reasons
                .iter()
                .any(|reason| reason.contains("awaiting-human-review") && reason.contains(closer)),
            "expected awaiting-human-review naming {closer}, got {reasons:?}\n{body}"
        );
    }
}
