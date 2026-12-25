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

//! NEIGHBOURS — production declared contract text for the six uncontracted
//! callees standing between `flb_input_chunk_create` and its production
//! discharge (`docs/reports/remaining-neighbours/README.md`).
//!
//! Card PROD-CONTRACTS landed the logging family, the name accessor and the
//! routes-mask helpers, and measured that C6 — the constructor's success exit —
//! still refuses in production. Its
//! `the_remaining_production_blocker_is_one_uncontracted_neighbour` isolated the
//! cause by withdrawing ONE declaration and reproducing the production refusal
//! exactly, and named six uncontracted neighbours: `generate_chunk_name`,
//! `cio_chunk_is_up`, `cio_chunk_up_force`, `input_chunk_write_header`,
//! `flb_time_now` and `cio_chunk_down`.
//!
//! This card reads each of those six pinned bodies and lands all six as
//! production contract text, in three new modules.
//!
//! **Every declaration is a TRUSTED ASSUMPTION.** Each was read against the
//! pinned upstream body at Fluent Bit
//! `66910c10a4d7eafa810b84229cf2dcf7b0f26f97` and is cited by file and line in
//! its module header; nothing in this card analyzes a C body. A function-level
//! `Safe` that rests on one is `Safe` **relative to** it, and is never a proof
//! of the C implementation.
//!
//! Three legs, all through the public gateway entry points only: a held-out
//! generic `n_*` family, the byte-verbatim real source, and adversarial
//! substitutions at every new site class.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CSourceInput, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "../../../tests/support/contract_locks.rs"]
mod contract_locks;
#[path = "support/text.rs"]
mod text;
use text::{normalize_newlines, strip_licence_notice};

/// **The three production contract modules this card lands.**
const HELPERS: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/input_chunk_helpers.qv"
);
const TIME: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/time.qv");
const RESIDENCY: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/chunk_residency.qv");

/// The production modules card PROD-CONTRACTS landed, byte-unchanged.
const LOGGING: &str =
    include_str!("../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/logging.qv");
const CHUNK_NAME: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/input_chunk_name.qv"
);
const ROUTES_MASK: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/routes_mask.qv"
);
/// Card HASH-CONTRACTS' module, byte-unchanged.
const PUBLICATION: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/hash_table_publication.qv"
);
/// The production constructor/destructor pair, byte-unchanged.
const OPEN_CLOSE: &str = include_str!(
    "../../../providers/qcore-provider-chunkio/contracts/chunkio/resource_open_close.qv"
);

/// The earlier cards' fixture premise sets, all byte-unchanged.
const PRELUDE: &str = include_str!("fixtures/o04/prelude.c");
const STORAGE_INPUT: &str = include_str!("fixtures/o04/flb_storage_input.h.txt");
const CALLER: &str = include_str!("fixtures/o04/flb_input_chunk_create.c.txt");
const CONSTRUCTOR: &str = include_str!("fixtures/o04/cio_chunk_open.c.txt");
const PATH_CONTRACTS: &str = include_str!("fixtures/contracts/o04_path.qv");
const B08_CALLEES: &str = include_str!("fixtures/contracts/o04_b08_callees.qr");
const OTHER_CALLEES: &str = include_str!("fixtures/contracts/hash_contracts_callees.qr");

const GENERIC: &str = include_str!("fixtures/contracts/neighbours_generic.qv");

/// The existing rejection an uncontracted call in a condition keeps.
const CONDITION: &str = "unmodeled call, aggregate or indirect access in branch condition";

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
            eprintln!("skipping Clang-dependent NEIGHBOURS test: {reason}");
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

fn unsupported(summary: &LegacyFunctionSummary) -> Vec<&str> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.as_str()),
            _ => None,
        })
        .collect()
}

fn leaks(summary: &LegacyFunctionSummary) -> Vec<usize> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match diagnostic.kind {
            LegacyDiagnosticKind::Leak { acquisition_line } => Some(acquisition_line),
            _ => None,
        })
        .collect()
}

/// A production module's declarations without its `module contract;` header, so
/// several modules concatenate into one loadable text. The module texts
/// themselves are byte-unchanged; only the concatenation drops the repeated
/// header (with the file's leading licence notice, which precedes it), and the
/// assertion below fails if a module ever stops carrying one.
fn declarations_of(module: &str) -> String {
    let normalized = normalize_newlines(module);
    let mut module = strip_licence_notice(&normalized);
    while let Some(rest) = module
        .strip_prefix("//")
        .and_then(|s| s.split_once('\n').map(|(_, rest)| rest))
        .or_else(|| module.strip_prefix('\n'))
    {
        module = rest;
    }
    let header = "module contract;\n";
    assert!(
        module.starts_with(header),
        "a production contract module must declare `module contract;`"
    );
    module[header.len()..].to_owned()
}

// --------------------------------------------------------------------------
// Held-out generic family
// --------------------------------------------------------------------------

const DECLARATIONS: &str = "\
void *n_open(int size); \
void n_close(void *handle); \
int n_is_up(void *handle); \
int n_up(void *handle); \
int n_down(void *handle); \
void n_name(void *instance, char *out_buf, int buf_size); \
int n_header(void *handle, int kind, char *tag, int tag_len); \
double n_clock(void);";

fn analyze_with(contracts: &str, body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS} {body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &load("neighbours_generic.qcore", contracts),
    )
    .unwrap_or_else(|error| panic!("generic fixture rejected by Clang: {error:?}\n{source}"))
}

fn summary_with(contracts: &str, body: &str, entry: &str) -> LegacyFunctionSummary {
    function(program(&analyze_with(contracts, body, entry)), entry).clone()
}

fn summary_of(body: &str, entry: &str) -> LegacyFunctionSummary {
    summary_with(&normalize_newlines(GENERIC), body, entry)
}

/// The generic mirror of `flb_input_chunk_create`'s residency shape: acquire,
/// interrogate, transition, write a header, read a clock, transition back, and
/// hand the handle to the caller. Every failure arm releases, and the success
/// arm escapes.
const RESIDENCY_BODY: &str = "\
void *n_create(void *instance, char *tag, int tag_len) { \
    char name[64]; \
    void *handle; \
    int ret; \
    int set_down = 0; \
    double created; \
    n_name(instance, name, 63); \
    handle = n_open(64); \
    if (!handle) { return 0; } \
    ret = n_is_up(handle); \
    if (ret == 0) { \
        ret = n_up(handle); \
        if (ret == -1) { n_close(handle); return 0; } \
        set_down = 1; \
    } \
    ret = n_header(handle, 1, tag, tag_len); \
    if (ret == -1) { n_close(handle); return 0; } \
    created = n_clock(); \
    (void) created; \
    if (set_down == 1) { n_down(handle); } \
    return handle; \
}";

/// **The headline for the generic family.** The whole residency shape is
/// admitted end to end and the caller's own obligation settles on every exit:
/// no refusal, and no leak.
#[test]
fn the_residency_shape_is_admitted_end_to_end() {
    if !clang_available() {
        return;
    }
    let summary = summary_of(RESIDENCY_BODY, "n_create");
    assert!(
        unsupported(&summary).is_empty(),
        "unexpected refusals: {:?}",
        unsupported(&summary)
    );
    assert!(
        leaks(&summary).is_empty(),
        "unexpected leaks: {:?}",
        leaks(&summary)
    );
    let result = analyze_with(&normalize_newlines(GENERIC), RESIDENCY_BODY, "n_create");
    let certificate = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate,
        other => panic!("expected Safe for the admitted residency shape: {other:?}"),
    };
    check_legacy_safety_certificate(&certificate)
        .expect("the certificate rechecks from its own retained sources");
}

/// **Precision in the defect direction too.** The same body with one failure
/// arm's release deleted is `Unsafe` with exactly one leak: admitting the
/// residency calls does not admit the leak they surround.
#[test]
fn an_admitted_residency_shape_does_not_hide_a_leak() {
    if !clang_available() {
        return;
    }
    let leaky = RESIDENCY_BODY.replace(
        "if (ret == -1) { n_close(handle); return 0; } \
    created = n_clock();",
        "if (ret == -1) { return 0; } \
    created = n_clock();",
    );
    assert_ne!(leaky, RESIDENCY_BODY, "the substitution did not apply");
    let summary = summary_of(&leaky, "n_create");
    assert_eq!(
        leaks(&summary).len(),
        1,
        "expected exactly one leak: {:?} / {:?}",
        leaks(&summary),
        unsupported(&summary)
    );
}

/// **Adversarial row 1: the modes are load-bearing in BOTH directions.**
///
/// `n_down` declared `resource_released` — the mode a careless reading of
/// "puts the chunk down" would reach for — discharges the caller's obligation
/// instead, so the arm that drops the handle without closing stops leaking.
/// That is precisely why the residency modes had to be read off the bodies:
/// neither `cio_chunk_down` nor `cio_chunk_up_force` frees the chunk, so
/// `resource_released` would be an unfaithful declaration that ERASES a real
/// obligation.
#[test]
fn the_residency_modes_are_load_bearing_in_both_directions() {
    if !clang_available() {
        return;
    }
    // A body whose only exit drops the handle after a `n_down`.
    let body = "\
void n_probe(void) { \
    void *handle; \
    handle = n_open(64); \
    if (!handle) { return; } \
    n_down(handle); \
}";
    let faithful = summary_of(body, "n_probe");
    assert_eq!(
        leaks(&faithful).len(),
        1,
        "the faithful borrowed declaration keeps the leak visible: {:?}",
        unsupported(&faithful)
    );
    let generic = normalize_newlines(GENERIC);
    let released = generic.replace(
        "extern fn n_down(handle: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(handle);",
        "extern fn n_down(handle: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_released(handle, nonnull);",
    );
    assert_ne!(released, generic, "the substitution did not apply");
    let substituted = summary_with(&released, body, "n_probe");
    assert!(
        leaks(&substituted).is_empty(),
        "the unfaithful `resource_released` discharges the obligation: {:?}",
        leaks(&substituted)
    );
}

/// **Adversarial row 2: withdrawing each declaration restores its refusal.**
/// Six substitutions on the same generic body, one per declaration this card
/// lands, each asserted to restore a refusal naming that callee.
#[test]
fn withdrawing_each_generic_declaration_restores_its_refusal() {
    if !clang_available() {
        return;
    }
    let generic = normalize_newlines(GENERIC);
    for (name, declaration) in [
        (
            "n_name",
            "extern fn n_name(instance: ptr<mut, u8>, out_buf: ptr<mut, u8>, buf_size: i32) -> unit",
        ),
        ("n_is_up", "extern fn n_is_up(handle: ptr<mut, u8>) -> i32"),
        ("n_up", "extern fn n_up(handle: ptr<mut, u8>) -> i32"),
        ("n_down", "extern fn n_down(handle: ptr<mut, u8>) -> i32"),
        (
            "n_header",
            "extern fn n_header(handle: ptr<mut, u8>, kind: i32, tag: ptr<mut, u8>, tag_len: i32) -> i32",
        ),
        ("n_clock", "extern fn n_clock() -> f64"),
    ] {
        let start = generic
            .find(declaration)
            .unwrap_or_else(|| panic!("the generic fixture no longer declares {name}"));
        let end = generic[start..]
            .find("};\n")
            .map(|offset| start + offset + 3)
            .expect("a declaration ends with `};`");
        let without = format!("{}{}", &generic[..start], &generic[end..]);
        let summary = summary_with(&without, RESIDENCY_BODY, "n_create");
        let refusals = unsupported(&summary);
        let expected = format!("call to uncontracted function `{name}`");
        assert!(
            refusals.iter().any(|text| *text == expected) || refusals.contains(&CONDITION),
            "withdrawing {name} must restore a refusal: {refusals:?}"
        );
        assert!(
            !refusals.is_empty(),
            "withdrawing {name} left the body fully admitted"
        );
    }
}

/// **Adversarial row 3: a tail actual that may carry a tracked identity is
/// still refused at the new sites.** The residency declarations decide their
/// statements; they do not widen what a logging tail may carry.
#[test]
fn a_tracked_handle_is_never_admitted_where_the_projection_tracks_it() {
    if !clang_available() {
        return;
    }
    // The handle's ADDRESS in a residency argument: an address-of escape is not
    // a borrowed actual under any declaration.
    let body = "\
void n_probe(void) { \
    void *handle; \
    handle = n_open(64); \
    if (!handle) { return; } \
    n_down((void *) &handle); \
    n_close(handle); \
}";
    let summary = summary_of(body, "n_probe");
    assert!(
        !unsupported(&summary).is_empty() || !leaks(&summary).is_empty(),
        "an address-of escape must not be silently admitted"
    );
}

/// **Contract substitution, one per new declaration.** The certificate the
/// admitted body produced is rechecked against a contract table built from
/// SUBSTITUTED text: each of the five pointer-taking declarations in turn has
/// its faithful `resource_borrowed` replaced by `resource_released`, the mode a
/// careless reading would reach for. The independent recheck must refuse every
/// one — the certificate rests on the declared text it retained, not on the
/// shape of the body it described.
#[test]
fn a_certificate_resting_on_the_new_modules_is_rederived_from_its_own_sources() {
    if !clang_available() {
        return;
    }
    let generic = normalize_newlines(GENERIC);
    let result = analyze_with(&generic, RESIDENCY_BODY, "n_create");
    let certificate = match result {
        UnrestrictedLegacyResult::Safe(certificate) => certificate,
        other => panic!("expected Safe: {other:?}"),
    };
    check_legacy_safety_certificate(&certificate).expect("the unmutated certificate rechecks");
    for (callee, parameter) in [
        ("n_is_up", "handle"),
        ("n_up", "handle"),
        ("n_down", "handle"),
        ("n_header", "handle"),
        ("n_name", "out_buf"),
    ] {
        let start = generic
            .find(&format!("extern fn {callee}("))
            .unwrap_or_else(|| panic!("the fixture no longer declares {callee}"));
        let end = generic[start..]
            .find("};\n")
            .map(|offset| start + offset + 3)
            .expect("a declaration ends with `};`");
        let faithful = format!("ensures normal resource_borrowed({parameter});");
        let unfaithful = format!("ensures normal resource_released({parameter}, nonnull);");
        let declaration = generic[start..end].replace(&faithful, &unfaithful);
        assert_ne!(
            declaration,
            generic[start..end],
            "the {callee} substitution did not apply"
        );
        let substituted = format!("{}{declaration}{}", &generic[..start], &generic[end..]);
        let mut mutated = certificate.clone();
        mutated.contracts = load("neighbours_generic.qcore", &substituted);
        assert!(
            check_legacy_safety_certificate(&mutated).is_err(),
            "a certificate rechecked against a substituted `{callee}` declaration must be refused"
        );
    }
}

// --------------------------------------------------------------------------
// Real source
// --------------------------------------------------------------------------

/// The upstream logging macros, reproduced verbatim from card PROD-CONTRACTS'
/// own test so this card's real-source leg preprocesses to exactly the
/// production shape.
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
        "the o04 prelude no longer carries the logging prototypes this card replaces"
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

/// **The six fixture premises this card replaces with production text.** Each
/// name is cut from the fixture that carried it, and supplied instead by one of
/// the three modules under `the canonical contract corpus`. The fixture FILES stay
/// byte-unchanged on disk, so cards O04, O04-ARMS, O04-B08, O04-READ-BOUND,
/// O04-B09B10, O04-TRACE, HASH-CONTRACTS and PROD-CONTRACTS keep their exact
/// premise sets and their exact measurements.
const REPLACED: [&str; 6] = [
    "extern fn cio_chunk_is_up(",
    "extern fn cio_chunk_up_force(",
    "extern fn cio_chunk_down(",
    "extern fn generate_chunk_name(",
    "extern fn input_chunk_write_header(",
    "extern fn flb_time_now(",
];

/// The real caller's premise set with all six neighbours coming from the three
/// PRODUCTION modules, plus card PROD-CONTRACTS' four and the fixture premises
/// for everything else.
/// The ChunkIO residency declarations' log callback clause (card
/// W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH), exactly as the production module
/// spells it.
const LOG_CALLBACK_CLAUSE: &str =
    "    ensures normal resource_callback_member_invoked(ch, cio_options.log_cb, _, _, _, _, _);\n";

/// `text` with the log callback clause removed: the borrowed-only reading of
/// `cio_chunk_up_force`, `cio_chunk_down` and `_cio_file_up` that NEIGHBOURS
/// and W45-CALLEE-CASCADE-RESIDUAL shipped and
/// W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH replaced. A DERIVED control only: it
/// reads the callback as never invoked, the unconditional neutral contract
/// the W46 cards refuse, so a result under it isolates what the other
/// admissions decide and is never production.
fn neutral_residency(text: &str) -> String {
    let neutral = text.replace(LOG_CALLBACK_CLAUSE, "");
    assert_ne!(neutral, text, "no log callback clause to remove");
    neutral
}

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
        &load("neighbours_real.qcore", contracts),
    )
    .unwrap_or_else(|error| panic!("real-source fixture rejected by Clang: {error:?}"))
}

/// **THE HEADLINE — DELIBERATELY RE-PINNED by card NEIGHBOURS-CHAINED-TAIL.**
///
/// When this test was written it pinned **exactly one** surviving refusal on the
/// byte-verbatim upstream `flb_input_chunk_create`: an `indirect memory access`
/// on the `flb_error` arm of the `!chunk` exit, whose whole cause was the tail
/// actual `storage->stream->name`. Card NEIGHBOURS-CHAINED-TAIL admits that
/// shape — a tail actual at a **declared variadic data tail** position that is
/// exactly one admitted bounded typed access chain — so the fixture leg now
/// reaches **ZERO** diagnostics. The pin moves in the admitting direction and is
/// therefore stated loudly, with all three of its load-bearing negative halves
/// kept and one added:
///
///   * **31 diagnostics without the six declarations, 0 with them.** Six of the
///     thirty-one name a callee and one is the C6 tail refusal; the other
///     twenty-four are the aliasing and indirect-access cascade those seven
///     leave behind. All three of those facts are still asserted below,
///     unchanged.
///   * **The C6 statement itself is decided**, as before.
///   * **The admission is what decides the residual, and it is narrow.** The
///     added half re-measures the same statement with the same actual made
///     non-conforming — `storage->stream->name + 0`, pointer arithmetic the
///     chain rule refuses — and requires the *old* measurement back, verbatim:
///     exactly one `indirect memory access`. So the zero is the admission's,
///     not a widened gate's. (Card W47-ACCESS-PATH-POSITIONS re-pinned the
///     substitution: the former `storage->stream->name[0]` is a scalar byte the
///     W47 typed call-actual fallback now reads in the declared tail, while
///     pointer arithmetic stays refused by every route.)
///   * **No leak, in every state.**
///
/// Nothing here is promoted, and the reading of a zero has not changed. It is a
/// FUNCTION-LEVEL projection resting on twelve named declared contracts, each a
/// trusted assumption about a body read by hand, and never a proof of the C;
/// `the_real_program_is_not_promoted_by_this_card` keeps the program `Unknown`.
///
/// **And this fixture UNDERSTATES production, measured.** The caller excerpt is
/// byte-verbatim but its prelude is reduced, so the real headers' richer types
/// are absent here. On the pinned 185-unit corpus the same function stays
/// `Unknown` with twenty residual leaves this reduced prelude does not
/// reproduce; the card reports' §4 carries that measurement and this test
/// carries the fixture's.
#[test]
fn the_constructor_keeps_exactly_one_refusal_under_production_declarations() {
    if !clang_available() {
        return;
    }
    let source = real_source();
    // **Deliberate pin update, card W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH.**
    // Under production text `cio_chunk_up_force` (line 214) and
    // `cio_chunk_down` (line 259) state the configured ChunkIO log callback
    // they reach (`_cio_file_up`/`mmap_file` and `cio_file_down`/
    // `munmap_file` log through `cio_log_print`). This fixture unit stores
    // nothing into `cio_options.log_cb` and the call reads no run facts, so
    // both invocations are refused (`callback-member-open`); at Fluent Bit
    // 046accf6 the run's set is open too. The zero this test pinned rested on
    // the borrowed-only reading, which read the callback as never invoked.
    let production = function(
        program(&analyze_real(&source, &real_contracts())),
        "flb_input_chunk_create",
    )
    .clone();
    let open = |callee: &str| {
        format!(
            "call to `{callee}`: the callbacks stored in `cio_options.log_cb` are not a closed \
             set of functions (no store into `cio_options.log_cb` in this unit names a \
             function) (callback-member-open)"
        )
    };
    assert_eq!(
        production
            .diagnostics
            .iter()
            .map(|diagnostic| (diagnostic.line, diagnostic.kind.clone()))
            .collect::<Vec<_>>(),
        vec![
            (
                214,
                LegacyDiagnosticKind::Unsupported {
                    description: open("cio_chunk_up_force")
                }
            ),
            (
                259,
                LegacyDiagnosticKind::Unsupported {
                    description: open("cio_chunk_down")
                }
            ),
        ],
        "the constructor's production refusal vector moved"
    );
    assert!(leaks(&production).is_empty());
    // Every half below measures the chained-tail admission this test was
    // written for, under the derived borrowed-only control, so it still
    // isolates that admission.
    let real_contracts = || neutral_residency(&real_contracts());
    let result = analyze_real(&source, &real_contracts());
    let summary = function(program(&result), "flb_input_chunk_create").clone();
    assert_eq!(
        unsupported(&summary),
        Vec::<&str>::new(),
        "the constructor's refusal vector moved"
    );
    assert!(
        leaks(&summary).is_empty(),
        "the constructor must not leak: {:?}",
        leaks(&summary)
    );
    assert_eq!(
        summary.diagnostics.len(),
        0,
        "no diagnostic remains: {:?}",
        summary.diagnostics
    );

    // **The added load-bearing half.** The same actual, made non-conforming by
    // a construct every route refuses, restores the exact measurement this test
    // used to pin. The admission is narrow and it is what decides the residual.
    // **Deliberate pin update, card CG10-INDIRECT-ACCESS-SOLE-RESIDUALS round
    // 2** (rule 14d): the non-conforming spelling was pointer arithmetic,
    // `storage->stream->name + 0`, which rule 14d now reads at the tail (an
    // interior offset of a path whose roots are never bound), so it decides
    // nothing here any more (asserted below); the control is now `*&` over the
    // same path, which no reader reads.
    let offset = source.replace(
        "storage->stream->name, name);",
        "storage->stream->name + 0, name);",
    );
    assert_ne!(offset, source, "the offset substitution did not apply");
    let read = function(
        program(&analyze_real(&offset, &real_contracts())),
        "flb_input_chunk_create",
    )
    .clone();
    assert_eq!(
        unsupported(&read),
        Vec::<&str>::new(),
        "rule 14d reads an interior offset at the tail"
    );
    assert!(leaks(&read).is_empty());
    let arithmetic = source.replace(
        "storage->stream->name, name);",
        "*&storage->stream->name, name);",
    );
    assert_ne!(
        arithmetic, source,
        "the indirection substitution did not apply"
    );
    let refused = function(
        program(&analyze_real(&arithmetic, &real_contracts())),
        "flb_input_chunk_create",
    )
    .clone();
    assert_eq!(
        unsupported(&refused),
        vec!["indirect memory access is outside the resource projection"],
        "an unread tail actual must keep the original refusal"
    );
    assert!(leaks(&refused).is_empty());

    // And the before-state, measured in the same run so the movement is not
    // asserted from memory.
    let mut without = real_contracts();
    for signature in REPLACED {
        without = without_declaration(&without, signature);
    }
    let before = function(
        program(&analyze_real(&source, &without)),
        "flb_input_chunk_create",
    )
    .clone();
    // **Deliberate pin update, card W44-INDIRECT-CALL-ARGUMENT-ACCESS.** This
    // count was 31. In the before-state (the replaced declarations withdrawn)
    // the call argument rule admits typed reads at `Borrowed` and tail
    // positions of the calls that remain contracted, so 11 fewer diagnostics
    // remain; the rule was measured off and on in one tree, and off it
    // reproduces 31. The load-bearing half, below, is unchanged: the
    // before-state still names every uncontracted callee.
    // **Deliberate pin update, card W45-CALLEE-SUMMARY-CASCADE** (the
    // `AGGREGATE-NULL-TEST-AFTER-RELEASE` repair): 20 → 21. The aggregate null
    // test `if (ic->routes_mask == NULL)` now carries the typed read of `ic`,
    // which does not resolve in this before-state (its constructor's
    // declaration is withdrawn), so one `UnknownAlias ic` is added. Measured
    // with the repair off in the same tree: 20.
    // W46 typed scalar statements additionally retain the unresolved `chunk`
    // base at line 248 when the constructor declarations are withdrawn.
    // **Deliberate pin update, card CG10-BOUND-UNTRACKED-ROOTS** (rule 11d):
    // 22 → 21. The read through `in` at line 204 precedes every refusal on
    // its path (the first uncontracted call is at line 205), so the per-path
    // premise reads `in` as an untracked borrowed object there and its
    // `UnknownAlias in` is gone; `in` keeps its obligation at 237 and 242,
    // after the refused calls. Measured with the premise off in the same
    // tree: 22.
    // **Deliberate pin update, card CONTRACT-NORETURN-AND-BORROWED-TAILS**:
    // 21 → 20 under the production text, which now declares
    // `flb_log_print`'s tail `resource_variadic_borrowed_tail()`. In this
    // before-state the C6 statement's `tag` is risky (the withdrawn
    // `input_chunk_write_header` seeds it), so the data tail refused it; the
    // borrowed tail reads it as a borrowed place (rule 11w, T8) and the tail
    // refusal is gone, while every withdrawn callee keeps its own refusal. The
    // 21 is still measured, in the same run, with the data-tail text.
    // **Deliberate pin update, card NULL-SAFETY-PROPERTY** (rule 14n, USER
    // DECISION 2026-10-10, decision 1): 20 -> 19 and data tail 21 -> 20. In
    // this before-state `storage` (`storage = in->storage`, line 204) is a
    // target-free, possibly-null borrowed alias; its dereference at line 206
    // is read non-null under the named premise
    // `null-deref:flb_input_chunk_create:206:storage` the summary lists, so
    // its `UnknownAlias storage` is gone. Every withdrawn callee keeps its own
    // refusal.
    assert!(
        before
            .null_premises
            .iter()
            .any(|premise| premise.line == 206 && premise.variable == "storage"),
        "the premise on `storage` is listed: {:?}",
        before.null_premises
    );
    // **Deliberate pin update, card NULLABLE-GUARDED-RELEASE** (rule 74c):
    // 19 -> 9. The body spells member addresses through `ic` and `in`
    // (`&ic->...`, `&in->...`), which take addresses in `*ic` and `*in`, not
    // their slots; rule 10a's frame now spares both names from the refused
    // statements, so the ten `UnknownAlias` leaves their poisoned bindings
    // produced are gone. Every withdrawn callee keeps its own refusal.
    assert_eq!(
        before.diagnostics.len(),
        9,
        "the before-state diagnostic count moved: {:?}",
        before.diagnostics
    );
    let before_data_tail = function(
        program(&analyze_real(&source, &with_data_tail(&without))),
        "flb_input_chunk_create",
    )
    .clone();
    // **Deliberate pin update, card NULLABLE-GUARDED-RELEASE** (rule 74c):
    // 20 -> 14, the same frame reading; under the data tail the refused tail
    // statement still poisons `ic` and `in` after it, so five `UnknownAlias`
    // leaves and the nullable `ic` leaf remain here.
    assert_eq!(
        before_data_tail.diagnostics.len(),
        14,
        "the data-tail before-state diagnostic count moved: {:?}",
        before_data_tail.diagnostics
    );
    for callee in [
        "generate_chunk_name",
        "cio_chunk_is_up",
        "cio_chunk_up_force",
        "input_chunk_write_header",
        "flb_time_now",
        "cio_chunk_down",
    ] {
        let expected = format!("call to uncontracted function `{callee}`");
        assert!(
            unsupported(&before).iter().any(|text| *text == expected),
            "the before-state must name {callee}"
        );
    }
    // The C6 tail refusal card PROD-CONTRACTS isolated is present before and
    // absent after under the data tail; under the production borrowed tail it
    // is absent in both (CONTRACT-NORETURN-AND-BORROWED-TAILS).
    let tail = "arguments beyond the declared parameters of `flb_log_print` are outside the resource projection";
    assert!(
        unsupported(&before_data_tail).contains(&tail),
        "{:?}",
        unsupported(&before_data_tail)
    );
    assert!(
        !unsupported(&before).contains(&tail),
        "{:?}",
        unsupported(&before)
    );
    assert!(!unsupported(&summary).contains(&tail));
}

/// The contract text with every borrowed tail replaced by the data tail it
/// strengthens: `flb_log_print`'s declaration before card
/// CONTRACT-NORETURN-AND-BORROWED-TAILS, so the earlier cards' measurements
/// stay reproducible.
fn with_data_tail(text: &str) -> String {
    let old = text.replace(
        "ensures normal resource_variadic_borrowed_tail();",
        "ensures normal resource_variadic_data_tail();",
    );
    assert_ne!(old, text, "no borrowed tail to replace");
    old
}

/// **The residual isolated by substitution.** Replacing the one chained
/// pointer-field tail actual with the plain local array the same statement
/// already passes leaves the constructor with ZERO diagnostics.
///
/// This is a PROBE on a derived source, and its substitution is asserted to
/// have applied. It is evidence about where the remaining refusal comes from —
/// one actual, in one argument list, on one failure arm — and it is not a claim
/// about the upstream code, which is byte-unchanged in every other test here.
/// Extending the chained-access admission to a pointer-typed final field is a
/// checker question with a real soundness obligation (the read yields a pointer
/// the projection does not track), and this contract-text card deliberately
/// does not take it.
///
/// **SUPERSEDED, and retained as a control.** Card NEIGHBOURS-CHAINED-TAIL took
/// that checker question. The un-probed source now reaches zero too — see
/// `the_constructor_keeps_exactly_one_refusal_under_production_declarations`,
/// which was re-pinned in the admitting direction and carries the narrowness
/// half. The assertion below is byte-unchanged: the probe still applies and
/// still decides. It measured a real isolation and it still holds; what it no
/// longer isolates is a *difference*.
///
/// One correction the implementation measured, recorded rather than smoothed
/// over: the cause was NOT that the final field is pointer-typed.
/// `borrowable_field` has always admitted a pointer member, and the depth-one
/// SCALAR access `storage->flag` refused in a tail position identically. The
/// cause was premise **T2** of the variadic-tail walker, which refused every
/// member access outright, ahead of the chain rule ever being consulted.
#[test]
fn withdrawing_the_chained_tail_actual_decides_the_constructor() {
    if !clang_available() {
        return;
    }
    let source = real_source();
    let probed = source.replace("storage->stream->name, name);", "name, name);");
    assert_ne!(probed, source, "the probe substitution did not apply");
    let summary = function(
        // Card W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH: under the derived
        // borrowed-only control (production refuses the two residency calls'
        // log callback, see the headline).
        program(&analyze_real(
            &probed,
            &neutral_residency(&real_contracts()),
        )),
        "flb_input_chunk_create",
    )
    .clone();
    assert!(
        summary.diagnostics.is_empty(),
        "the chained tail actual is the whole residual: {:?}",
        summary.diagnostics
    );
}

/// **The isolation experiment, re-run against the new state.** Card
/// PROD-CONTRACTS withdrew `input_chunk_write_header` alone and reproduced the
/// production refusal. With the six neighbours now production text, the same
/// one-withdrawal experiment still reproduces the same refusal — the
/// declaration is load-bearing, and it is load-bearing from `the canonical contract corpus`
/// rather than from a fixture.
#[test]
fn withdrawing_one_neighbour_still_reproduces_the_refusal() {
    if !clang_available() {
        return;
    }
    let source = real_source();
    let contracts = real_contracts();
    let without = without_declaration(&contracts, "extern fn input_chunk_write_header(");
    assert_ne!(without, contracts, "the withdrawal did not apply");
    let summary = function(
        program(&analyze_real(&source, &without)),
        "flb_input_chunk_create",
    )
    .clone();
    // **Deliberate pin update, card CONTRACT-NORETURN-AND-BORROWED-TAILS.**
    // Under the production borrowed tail the withdrawn neighbour no longer
    // makes the C6 statement's tail refuse (T8 reads `tag` as a borrowed
    // place); the constructor still refuses, at the neighbour itself. Under
    // the data tail the isolated refusal is reproduced exactly as before.
    let refusals = unsupported(&summary);
    let tail = "arguments beyond the declared parameters of `flb_log_print` are outside the resource projection";
    assert!(!refusals.contains(&tail), "{refusals:?}");
    assert!(
        refusals.contains(&"call to uncontracted function `input_chunk_write_header`"),
        "{refusals:?}"
    );
    let data_tail = function(
        program(&analyze_real(&source, &with_data_tail(&without))),
        "flb_input_chunk_create",
    )
    .clone();
    let refusals = unsupported(&data_tail);
    assert!(
        refusals.contains(&tail),
        "the isolated refusal is reproduced: {refusals:?}"
    );
    // The gate stays decided: the neighbour affects the tail actual, not the
    // branch condition.
    assert!(!refusals.contains(&CONDITION), "{refusals:?}");
}

/// **Every one of the six is load-bearing, measured one withdrawal at a time.**
/// Withdrawing any single production declaration leaves the constructor with at
/// least one refusal, so none of the six is decoration.
#[test]
fn withdrawing_any_single_neighbour_leaves_the_constructor_refusing() {
    if !clang_available() {
        return;
    }
    let source = real_source();
    let contracts = real_contracts();
    for signature in REPLACED {
        let without = without_declaration(&contracts, signature);
        let summary = function(
            program(&analyze_real(&source, &without)),
            "flb_input_chunk_create",
        )
        .clone();
        assert!(
            !unsupported(&summary).is_empty(),
            "withdrawing `{signature}` left the constructor fully admitted"
        );
    }
}

/// **A `Safe` function is not a `Safe` unit, and this card promotes nothing.**
/// The fixture program is not `Safe`: `cio_chunk_open`, in the same translation
/// unit, keeps its own refusals, exactly as card O04 recorded.
#[test]
fn the_real_program_is_not_promoted_by_this_card() {
    if !clang_available() {
        return;
    }
    let source = real_source();
    let result = analyze_real(&source, &real_contracts());
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "the fixture program must not be reported Safe"
    );
    let summary = function(program(&result), "cio_chunk_open").clone();
    assert!(
        !unsupported(&summary).is_empty() || !leaks(&summary).is_empty(),
        "the constructor's own callee keeps its refusals"
    );
}

/// The modules under test are the files under `the canonical contract corpus`, all six
/// declarations are in force through the real production manifest, and the
/// clock declaration carries its own C result type rather than an integer
/// projection of it.
#[test]
fn the_modules_under_test_are_the_production_ones() {
    assert!(HELPERS.contains("extern fn generate_chunk_name("));
    assert!(HELPERS.contains("extern fn input_chunk_write_header("));
    assert!(RESIDENCY.contains("extern fn cio_chunk_is_up("));
    assert!(RESIDENCY.contains("extern fn cio_chunk_up_force("));
    assert!(RESIDENCY.contains("extern fn cio_chunk_down("));
    // The measured faithfulness point this card rests on: `flb_time_now`
    // returns `double`, so it is declared `-> f64`. Card O04-B08's gateway
    // FIXTURE projected the same function onto `-> u64`; that is acceptable as
    // a fixture premise, where its header says so, and it is not what
    // production text may say.
    assert!(
        TIME.contains("extern fn flb_time_now() -> f64"),
        "the clock declaration must carry its own C result type"
    );
    for integer in [
        "extern fn flb_time_now() -> u64",
        "extern fn flb_time_now() -> i64",
    ] {
        assert!(
            !TIME.contains(integer),
            "an integer projection of a `double` result is an unfaithful declaration"
        );
    }
    // The three modules load together and with the rest of the manifest.
    let manifest = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../cycle19-resource-contracts.json");
    let contracts =
        qcore_contract::contract_loader::load_resource_contract_manifest(&manifest).unwrap();
    for name in [
        "generate_chunk_name",
        "input_chunk_write_header",
        "flb_time_now",
        "cio_chunk_is_up",
    ] {
        assert!(
            contracts.contract(name).is_some(),
            "{name} is not in force in the production manifest"
        );
    }
    // Card W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH: the two residency calls
    // state their log callback, so they are retaining declarations, withheld
    // from the plain function map.
    for name in ["cio_chunk_up_force", "cio_chunk_down"] {
        assert!(contracts.contract(name).is_none(), "{name} is plain");
        assert!(
            contracts.retaining_contract(name).is_some(),
            "{name} is not in force in the production manifest"
        );
    }
    // Card CONTRACT-COUNT-PINS-FROM-LOCKS: the manifest-selected module count
    // is the providers' resource views as their inventory locks state them
    // (`tests/support/contract_locks.rs`); the former literal and its
    // per-card history are in this file at base 25508ccaf.
    // This card's six declarations are asserted above by name, so the count
    // moving does not weaken what it pins.
    let selected = contract_locks::lock_totals(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    )
    .resource_view_modules;
    assert_eq!(contracts.source_assumptions().len(), selected);
}

// --------------------------------------------------------------------------
// Card W45-FB-BACKLOG-CIO-RETURN-CODES
// --------------------------------------------------------------------------

/// The size module the card appends `cio_chunk_get_real_size` to.
const SIZES: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/cio_chunk.qv");
/// Each module's text before the card's section is the module at the card's base.
const CARD_MARKER: &str = "// ## Card W45-FB-BACKLOG-CIO-RETURN-CODES";

fn card_contracts(with_card: bool) -> ResourceContracts {
    let cut = |text: &str| {
        let text = normalize_newlines(text);
        if with_card {
            declarations_of(&text)
        } else {
            declarations_of(text.split_once(CARD_MARKER).expect("the card marker").0)
        }
    };
    load(
        "w45_cio_return_codes.qcore",
        &format!("module contract;\n{}\n{}", cut(RESIDENCY), cut(SIZES)),
    )
}

/// The sb.c shapes, reduced: the `CIO_CORRUPTED` arm's error read, the size
/// read, and the lock the card leaves undeclared. `__PTRDIFF_TYPE__` keeps
/// `ssize_t` the same under LLP64 (docs/development/windows-types.md).
const CIO_PRELUDE: &str = "\
typedef __PTRDIFF_TYPE__ ssize_t; \
struct cio_chunk { int lock; int error_n; }; \
int cio_error_get(struct cio_chunk *ch); \
ssize_t cio_chunk_get_real_size(struct cio_chunk *ch); \
int cio_chunk_lock(struct cio_chunk *ch); \
int cio_chunk_up_force(struct cio_chunk *ch); ";

fn cio_caller(body: &str, with_card: bool) -> LegacyFunctionSummary {
    let source = format!("{CIO_PRELUDE}{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "caller",
        &card_contracts(with_card),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    function(program(&result), "caller").clone()
}

#[test]
fn the_card_declares_two_neutral_readers() {
    use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};
    let tip = card_contracts(true);
    for name in ["cio_error_get", "cio_chunk_get_real_size"] {
        let contract = tip
            .contract(name)
            .unwrap_or_else(|| panic!("{name} declared"));
        assert_eq!(contract.parameters, vec![ResourceParameterMode::Borrowed]);
        assert_eq!(contract.result, ResourceReturnMode::None);
        assert!(
            card_contracts(false).contract(name).is_none(),
            "{name} at base"
        );
    }
    // The log-callback reach (cio_file_sync's cio_log_error/cio_log_debug)
    // kept cio_chunk_lock undeclared at this card (W46's refusal of a neutral
    // contract). Card W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH declares it, with
    // the callback stated, after its own marker, so it is never plain.
    assert!(tip.contract("cio_chunk_lock").is_none());
    // cio_chunk_up_force keeps its borrowed custody; since
    // W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH it also states the log callback,
    // so it is a retaining declaration.
    let up = tip
        .retaining_contract("cio_chunk_up_force")
        .expect("declared");
    assert_eq!(
        up.contract.parameters,
        vec![ResourceParameterMode::Borrowed]
    );
}

/// C04.13 invariant 5: a disposition whose every class is
/// `resource_borrowed(ch)` (every `cio_chunk_up_force` code leaves the chunk
/// with its caller) is rejected, so no return-code clause can add to the
/// plain declaration.
#[test]
fn a_uniform_return_code_disposition_for_up_force_is_rejected() {
    let text = "module contract;\n\
        extern fn cio_chunk_up_force(ch: ptr<mut, u8>) -> i32\n\
        contract {\n\
            requires resource_contract_v1;\n\
            ensures normal resource_on_return(eq, 0, resource_borrowed(ch));\n\
            ensures normal resource_on_return(ne, 0, resource_borrowed(ch));\n\
            ensures normal resource_return_none();\n\
        };\n";
    let loaded = load_resource_contract_sources(&BTreeMap::from([(
        "uniform.qcore".to_owned(),
        text.to_owned(),
    )]));
    assert!(
        loaded.is_err(),
        "a degenerate disposition must be rejected: {loaded:?}"
    );
}

#[test]
fn the_error_and_size_reads_are_decided() {
    if !clang_available() {
        return;
    }
    let read = "int caller(struct cio_chunk *ch) { \
        int e; int ret; ssize_t s; \
        ret = cio_chunk_up_force(ch); \
        if (ret == -3) { e = cio_error_get(ch); return e == -10; } \
        s = cio_chunk_get_real_size(ch); return s > 0; }";
    let base = cio_caller(read, false);
    let reasons = unsupported(&base);
    assert!(
        reasons.contains(&"call to uncontracted function `cio_error_get`")
            && reasons.contains(&"call to uncontracted function `cio_chunk_get_real_size`"),
        "{base:?}"
    );
    // Card W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH: the two reads stay
    // decided; the one refusal left is `cio_chunk_up_force`'s log callback,
    // which this unit (no store into the member, no run facts) cannot close.
    let tip = cio_caller(read, true);
    assert_eq!(
        unsupported(&tip),
        vec![
            "call to `cio_chunk_up_force`: the callbacks stored in `cio_options.log_cb` are not \
             a closed set of functions (no store into `cio_options.log_cb` in this unit names a \
             function) (callback-member-open)"
        ],
        "{tip:?}"
    );
    assert!(leaks(&tip).is_empty(), "{tip:?}");
}

// --------------------------------------------------------------------------
// Card W45-FB-BACKLOG-CIO-NEUTRAL-LOG-REACH
// --------------------------------------------------------------------------

use qcore_c_gateway::callback_member_closure::{MemberFacts, read_unit};
use qcore_c_gateway::legacy_c::AnalysisStatus;
use qcore_c_gateway::member_run_facts::{RunMemberFacts, scoped};

/// The four ChunkIO calls that reach `cio_log_print`'s configured callback.
const LOG_REACH: [&str; 4] = [
    "cio_chunk_up_force",
    "cio_chunk_down",
    "_cio_file_up",
    "cio_chunk_lock",
];

/// `struct cio_options` / `struct cio_ctx` (`chunkio.h`) and `struct
/// cio_chunk` (`cio_chunk.h`), reduced to the members the bodies read, with
/// the four declarations. No `long` at a contract position, no enum
/// (docs/development/windows-types.md).
const LOG_RECORDS: &str = "\
struct cio_ctx;
struct cio_options { int initialized; int log_level; int (*log_cb)(struct cio_ctx *, int, const char *, int, char *); };
struct cio_ctx { int page_size; struct cio_options options; };
struct cio_chunk { int lock; int error_n; struct cio_ctx *ctx; };
int cio_chunk_up_force(struct cio_chunk *ch);
int cio_chunk_down(struct cio_chunk *ch);
int _cio_file_up(struct cio_chunk *ch, int enforced);
int cio_chunk_lock(struct cio_chunk *ch);
";

/// One caller per declaration.
const LOG_CALLERS: &str = "\
int call_cio_chunk_up_force(struct cio_chunk *ch) { return cio_chunk_up_force(ch); }
int call_cio_chunk_down(struct cio_chunk *ch) { return cio_chunk_down(ch); }
int call__cio_file_up(struct cio_chunk *ch) { return _cio_file_up(ch, 0); }
int call_cio_chunk_lock(struct cio_chunk *ch) { return cio_chunk_lock(ch); }
";

/// The production residency module, with an optional candidate module.
fn log_contracts(module: &str, extra: Option<&str>) -> ResourceContracts {
    let mut sources =
        BTreeMap::from([("chunkio/chunk_residency.qv".to_owned(), module.to_owned())]);
    if let Some(extra) = extra {
        sources.insert("extra.qv".to_owned(), extra.to_owned());
    }
    load_resource_contract_sources(&sources).expect("the residency module loads")
}

fn log_facts(body: &str) -> MemberFacts {
    let text = format!("{LOG_RECORDS}{body}");
    read_unit(
        &text,
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
    )
    .unwrap_or_else(|error| panic!("read: {error}\n{text}"))
}

fn log_row(
    callee: &str,
    module: &str,
    extra: Option<&str>,
    run: Option<std::sync::Arc<RunMemberFacts>>,
) -> (AnalysisStatus, Vec<String>) {
    let contracts = log_contracts(module, extra);
    let text = format!("{LOG_RECORDS}{LOG_CALLERS}");
    let name = format!("call_{callee}");
    let outcome = scoped(run, || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &text,
                ..Default::default()
            },
            &name,
            &contracts,
        )
    })
    .expect("analysed");
    let row = function(program(&outcome), &name);
    (
        row.status,
        unsupported(row).into_iter().map(str::to_owned).collect(),
    )
}

fn log_run(units: Vec<MemberFacts>) -> std::sync::Arc<RunMemberFacts> {
    std::sync::Arc::new(RunMemberFacts::new(units, BTreeMap::new()))
}

/// A log callback that borrows everything: the identity candidate.
const QUIET: &str = "module contract;

extern fn quiet_log(ctx: ptr<mut, u8>, level: i32, file: ptr<const, u8>, line: i32, msg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ctx);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(file);
    ensures normal resource_borrowed(line);
    ensures normal resource_borrowed(msg);
    ensures normal resource_return_none();
};
";

/// A log callback that releases the context it is handed.
const FREEING: &str = "module contract;

extern fn freeing_log(ctx: ptr<mut, u8>, level: i32, file: ptr<const, u8>, line: i32, msg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ctx, nonnull);
    ensures normal resource_borrowed(level);
    ensures normal resource_borrowed(file);
    ensures normal resource_borrowed(line);
    ensures normal resource_borrowed(msg);
    ensures normal resource_return_none();
};
";

/// Every one of the four states its custody borrowed AND the configured log
/// callback; none is a plain (user-neutral) declaration any more.
#[test]
fn the_four_log_reaching_calls_state_the_callback() {
    use qcore_schemas::callback::CallbackClause;
    use qcore_schemas::contract::ResourceParameterMode;
    let contracts = log_contracts(RESIDENCY, None);
    for name in LOG_REACH {
        assert!(contracts.contract(name).is_none(), "{name} is plain");
        let declared = contracts
            .retaining_contract(name)
            .unwrap_or_else(|| panic!("{name} declared"));
        assert!(
            declared
                .contract
                .parameters
                .iter()
                .all(|mode| *mode == ResourceParameterMode::Borrowed),
            "{name}: {:?}",
            declared.contract.parameters
        );
        let members = declared
            .callbacks
            .iter()
            .filter_map(|clause| match clause {
                CallbackClause::MemberInvoked { member, .. } => Some(member.spelling()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(members, vec!["cio_options.log_cb".to_owned()], "{name}");
        assert_eq!(declared.callbacks.len(), 1, "{name}");
    }
    // The residency predicate reaches no log call and stays plain.
    assert!(contracts.contract("cio_chunk_is_up").is_some());
}

/// Over the run's closed set, a call is decided exactly when every candidate
/// is the identity; with no run facts, over an open set and against an
/// effectful candidate it is refused. The earlier borrowed-only reading
/// decided the open case: the unconditional neutral contract the W46 cards
/// refuse, which this card replaces.
#[test]
fn the_log_callback_decides_only_over_a_closed_identity_set() {
    if !clang_available() {
        return;
    }
    let quiet = log_facts(
        "int quiet_log(struct cio_ctx *, int, const char *, int, char *);\n\
         void reg(struct cio_ctx *ctx) { ctx->options.log_cb = quiet_log; }\n",
    );
    let freeing = log_facts(
        "int freeing_log(struct cio_ctx *, int, const char *, int, char *);\n\
         void reg(struct cio_ctx *ctx) { ctx->options.log_cb = freeing_log; }\n",
    );
    let setter = log_facts(
        "void cio_set_log_callback(struct cio_ctx *ctx, void (*log_cb)) { ctx->options.log_cb = log_cb; }\n\
         void *any;\n\
         void reg(struct cio_ctx *ctx) { cio_set_log_callback(ctx, any); }\n",
    );
    let callers = || log_facts(LOG_CALLERS);
    for callee in LOG_REACH {
        // A closed set of identity candidates: decided.
        let (status, leaves) = log_row(
            callee,
            RESIDENCY,
            Some(QUIET),
            Some(log_run(vec![quiet.clone(), callers()])),
        );
        assert_eq!(status, AnalysisStatus::Safe, "{callee}: {leaves:?}");
        // A closed, empty run set invokes nothing: decided.
        let (status, leaves) = log_row(callee, RESIDENCY, None, Some(log_run(vec![callers()])));
        assert_eq!(status, AnalysisStatus::Safe, "{callee}: {leaves:?}");
        // Without the run's facts the unit's own empty set is refused.
        let (status, leaves) = log_row(callee, RESIDENCY, None, None);
        assert_ne!(status, AnalysisStatus::Safe, "{callee}");
        assert!(
            leaves
                .iter()
                .any(|leaf| leaf.contains("callback-member-open")),
            "{callee}: {leaves:?}"
        );
        // The Fluent Bit shape: a `void *` setter formal opens the set.
        let open = || Some(log_run(vec![setter.clone(), callers()]));
        let (status, leaves) = log_row(callee, RESIDENCY, None, open());
        assert_ne!(status, AnalysisStatus::Safe, "{callee}");
        assert!(
            leaves
                .iter()
                .any(|leaf| leaf.contains("callback-member-open")),
            "{callee}: {leaves:?}"
        );
        // A candidate that releases what it is handed: refused.
        let (status, leaves) = log_row(
            callee,
            RESIDENCY,
            Some(FREEING),
            Some(log_run(vec![freeing.clone(), callers()])),
        );
        assert_ne!(status, AnalysisStatus::Safe, "{callee}");
        assert!(
            leaves
                .iter()
                .any(|leaf| leaf.contains("callback-effectful")),
            "{callee}: {leaves:?}"
        );
        // A candidate with no contract in force: refused.
        let (status, leaves) = log_row(
            callee,
            RESIDENCY,
            None,
            Some(log_run(vec![quiet.clone(), callers()])),
        );
        assert_ne!(status, AnalysisStatus::Safe, "{callee}: {leaves:?}");
        // The replaced borrowed-only reading decided the open case.
        if callee != "cio_chunk_lock" {
            let (status, leaves) = log_row(callee, &neutral_residency(RESIDENCY), None, open());
            assert_eq!(status, AnalysisStatus::Safe, "{callee}: {leaves:?}");
        }
    }
}

// --------------------------------------------------------------------------
// Card W45-FB-CIO-LOG-CALLBACK-MEMBER-PATH-ACTUALS (rule 12k amended)
// --------------------------------------------------------------------------

/// The gate's refusal of a member-path actual.
const ACCESS: &str = "indirect memory access is outside the resource projection";

/// Fluent Bit's caller shapes (`flb_input_chunk.c`, `flb_storage.c`), one per
/// function: a member-path actual in a statement, an assignment, a guarded
/// whole-call return and a discarded call; and the two branch-condition
/// forms, a plain name and a member path.
const MEMBER_PATH_CALLERS: &str = "\
struct flb_input_chunk { int busy; struct cio_chunk *chunk; };
int cio_chunk_is_up(struct cio_chunk *ch);
int m_ret(struct flb_input_chunk *ic) { return cio_chunk_down(ic->chunk); }
int m_stmt(struct flb_input_chunk *ic) { cio_chunk_down(ic->chunk); return 0; }
int m_assign(struct flb_input_chunk *ic) { int ret; ret = cio_chunk_up_force(ic->chunk); return ret; }
int m_guarded(struct flb_input_chunk *ic) { if (cio_chunk_is_up(ic->chunk) == 1) { return cio_chunk_down(ic->chunk); } return 0; }
int m_file_up(struct flb_input_chunk *ic) { return _cio_file_up(ic->chunk, 0); }
int m_lock(struct flb_input_chunk *ic) { cio_chunk_lock(ic->chunk); return 0; }
int b_name(struct cio_chunk *src) { if (cio_chunk_down(src) != 0) { return -1; } return 0; }
int b_member(struct flb_input_chunk *ic) { if (cio_chunk_up_force(ic->chunk) != 0) { return -1; } return 0; }
";

const STATEMENT_FORMS: [&str; 6] = [
    "m_ret",
    "m_stmt",
    "m_assign",
    "m_guarded",
    "m_file_up",
    "m_lock",
];
const BRANCH_FORMS: [&str; 2] = ["b_name", "b_member"];

fn member_path_row(
    name: &str,
    module: &str,
    extra: Option<&str>,
    run: Option<std::sync::Arc<RunMemberFacts>>,
    body: &str,
) -> (AnalysisStatus, Vec<String>) {
    let contracts = log_contracts(module, extra);
    let text = format!("{LOG_RECORDS}{body}");
    let outcome = scoped(run, || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &text,
                ..Default::default()
            },
            name,
            &contracts,
        )
    })
    .expect("analysed");
    let row = function(program(&outcome), name);
    (
        row.status,
        unsupported(row).into_iter().map(str::to_owned).collect(),
    )
}

/// Over the open `cio_options.log_cb` set (Fluent Bit's `void *` setter), a
/// member-path actual and a branch-condition call name rule 12n's refusal
/// instead of the gate's or the condition's: still `Unknown`, no status move.
#[test]
fn a_member_path_actual_names_the_open_member() {
    if !clang_available() {
        return;
    }
    let setter = log_facts(
        "void cio_set_log_callback(struct cio_ctx *ctx, void (*log_cb)) { ctx->options.log_cb = log_cb; }\n\
         void *any;\n\
         void reg(struct cio_ctx *ctx) { cio_set_log_callback(ctx, any); }\n",
    );
    let unit = log_facts(MEMBER_PATH_CALLERS);
    let open = || Some(log_run(vec![setter.clone(), unit.clone()]));
    for name in STATEMENT_FORMS.iter().chain(&BRANCH_FORMS) {
        let (status, leaves) = member_path_row(name, RESIDENCY, None, open(), MEMBER_PATH_CALLERS);
        assert_eq!(status, AnalysisStatus::Unknown, "{name}: {leaves:?}");
        assert!(
            leaves
                .iter()
                .any(|leaf| leaf.contains("callback-member-open")),
            "{name}: {leaves:?}"
        );
        assert!(
            !leaves
                .iter()
                .any(|leaf| leaf.contains(ACCESS) || leaf.contains(CONDITION)),
            "{name}: {leaves:?}"
        );
    }
}

/// Over a closed identity set the same shapes are decided by the existing
/// routes (W44's member read, the B02 condition call, rule 5h): the
/// re-attribution admits nothing of its own.
#[test]
fn a_closed_member_set_decides_the_member_path_actuals() {
    if !clang_available() {
        return;
    }
    let quiet = log_facts(
        "int quiet_log(struct cio_ctx *, int, const char *, int, char *);\n\
         void reg(struct cio_ctx *ctx) { ctx->options.log_cb = quiet_log; }\n",
    );
    let unit = log_facts(MEMBER_PATH_CALLERS);
    for name in STATEMENT_FORMS.iter().chain(&BRANCH_FORMS) {
        let closed = Some(log_run(vec![quiet.clone(), unit.clone()]));
        let (status, leaves) =
            member_path_row(name, RESIDENCY, Some(QUIET), closed, MEMBER_PATH_CALLERS);
        assert_eq!(status, AnalysisStatus::Safe, "{name}: {leaves:?}");
    }
}

/// Fail-closed: a declaration with a custody effect beside the member
/// invocation, and an actual neither reader recognises, keep the older text.
#[test]
fn a_custody_effect_or_an_unread_actual_keeps_the_older_refusal() {
    if !clang_available() {
        return;
    }
    let releasing = RESIDENCY.replacen(
        "extern fn cio_chunk_down(ch: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_borrowed(ch);",
        "extern fn cio_chunk_down(ch: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_released(ch, nonnull);",
        1,
    );
    assert_ne!(
        releasing, RESIDENCY,
        "cio_chunk_down's custody was rewritten"
    );
    let setter = log_facts(
        "void cio_set_log_callback(struct cio_ctx *ctx, void (*log_cb)) { ctx->options.log_cb = log_cb; }\n\
         void *any;\n\
         void reg(struct cio_ctx *ctx) { cio_set_log_callback(ctx, any); }\n",
    );
    let unit = log_facts(MEMBER_PATH_CALLERS);
    for (name, older) in [("m_stmt", ACCESS), ("b_name", CONDITION)] {
        let (status, leaves) = member_path_row(
            name,
            &releasing,
            None,
            Some(log_run(vec![setter.clone(), unit.clone()])),
            MEMBER_PATH_CALLERS,
        );
        assert_ne!(status, AnalysisStatus::Safe, "{name}: {leaves:?}");
        assert!(
            leaves.iter().any(|leaf| leaf.contains(older)),
            "{name}: {leaves:?}"
        );
    }
    // An actual neither reader recognises (a nested call) keeps the gate's
    // refusal.
    let nested = "\
struct flb_input_chunk { int busy; struct cio_chunk *chunk; };
struct flb_input_chunk *pick(void);
int n_nested(void) { cio_chunk_down(pick()->chunk); return 0; }
";
    let unit = log_facts(nested);
    let (status, leaves) = member_path_row(
        "n_nested",
        RESIDENCY,
        None,
        Some(log_run(vec![setter, unit])),
        nested,
    );
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        !leaves
            .iter()
            .any(|leaf| leaf.contains("callback-member-open")),
        "{leaves:?}"
    );
}
