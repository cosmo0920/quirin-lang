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

//! Card LOG-PRINT-BODY-CONTRACTS: the shipped declarations of `cmt_log_print`
//! (`quirin-provider-cmetrics`, `cmetrics/logging.qv`) and `cio_log_print`
//! (`qcore-provider-chunkio`, `chunkio/logging.qv`), read through rule 12n.
//!
//! Each states the five fixed parameters borrowed and the context's log
//! callback member invoked with `(ctx, level, file, line, _)`; neither states
//! a variadic tail, because the resource loader refuses one beside a callback
//! clause. The controls, over records shaped as the pinned headers declare
//! them:
//!
//! * a member the run closes empty (cmetrics: no store) invokes nothing, so a
//!   call with no tail actual is decided; without the run's facts it is
//!   refused;
//! * a call that passes an actual after `fmt` stays refused (the declaration
//!   is the refusing direction for a variadic C function);
//! * a member stored from a setter's `void *` formal (chunkio's
//!   `cio_set_log_callback`) is open, and the call is refused;
//! * an effectful candidate is refused, so the callback is never read benign;
//! * the loader refuses the tail beside the callback clause (the missing
//!   form VARIADIC-TAIL-BESIDE-CALLBACK-CLAUSES).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use qcore_c_gateway::callback_member_closure::{MemberFacts, read_unit};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    analyze_unrestricted_c11,
};
use qcore_c_gateway::member_run_facts::{RunMemberFacts, scoped};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const CMETRICS: &str =
    include_str!("../../../providers/quirin-provider-cmetrics/contracts/cmetrics/logging.qv");
const CHUNKIO: &str =
    include_str!("../../../providers/qcore-provider-chunkio/contracts/chunkio/logging.qv");

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent log printer test: {reason}");
            false
        }
    }
}

/// `struct cmt` (`lib/cmetrics/include/cmetrics/cmetrics.h:52-54`) and
/// `struct cio_options` / `struct cio_ctx` (`lib/chunkio/include/chunkio/chunkio.h:70-90`),
/// reduced to the members the bodies read, with the pinned declarations of
/// the two printers and the chunkio setter.
const RECORDS: &str = "\
struct cmt { int log_level; void (*log_cb)(void *, int, const char *, int, const char *); };
struct cio_ctx;
struct cio_options { int initialized; int log_level; int (*log_cb)(struct cio_ctx *, int, const char *, int, char *); };
struct cio_ctx { int page_size; struct cio_options options; };
void cmt_log_print(void *ctx, int level, const char *file, int line, const char *fmt, ...);
void cio_log_print(void *ctx, int level, const char *file, int line, const char *fmt, ...);
void cio_set_log_callback(struct cio_ctx *ctx, void (*log_cb));
void *malloc(unsigned long);
void free(void *);
";

/// The callers: no tail actual, a tail actual, and a tail actual that is a
/// tracked allocation.
const CALLERS: &str = "\
int no_tail(struct cmt *cmt) { cmt_log_print(cmt, 1, \"f.c\", 3, \"no tail\"); return 0; }
int with_tail(struct cmt *cmt, int n) { cmt_log_print(cmt, 1, \"f.c\", 4, \"%d\", n); return 0; }
int cio_no_tail(struct cio_ctx *cio) { cio_log_print(cio, 1, \"f.c\", 5, \"no tail\"); return 0; }
";

/// The shipped modules, with an optional fixture module of candidates.
fn contracts(extra: Option<&str>) -> ResourceContracts {
    let mut sources = BTreeMap::from([
        ("cmetrics/logging.qv".to_owned(), CMETRICS.to_owned()),
        ("chunkio/logging.qv".to_owned(), CHUNKIO.to_owned()),
    ]);
    if let Some(extra) = extra {
        sources.insert("extra.qv".to_owned(), extra.to_owned());
    }
    load_resource_contract_sources(&sources).expect("the shipped log printer declarations load")
}

fn facts(body: &str) -> MemberFacts {
    let text = format!("{RECORDS}{body}");
    read_unit(
        &text,
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
    )
    .unwrap_or_else(|error| panic!("read: {error}\n{text}"))
}

fn run(units: Vec<MemberFacts>) -> Arc<RunMemberFacts> {
    Arc::new(RunMemberFacts::new(units, BTreeMap::new()))
}

fn row_of(
    name: &str,
    extra: Option<&str>,
    run: Option<Arc<RunMemberFacts>>,
) -> (AnalysisStatus, Vec<String>) {
    let contracts = contracts(extra);
    let text = format!("{RECORDS}{CALLERS}");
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
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    let row = &summary.functions[name];
    let leaves = row
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect();
    (row.status, leaves)
}

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_owned()).collect()
}

/// cmetrics: no unit stores into `cmt.log_cb`, so over the run's facts the
/// set is closed and empty and a call with no tail actual is the identity.
#[test]
fn a_member_no_unit_stores_invokes_nothing_over_the_run() {
    if !clang_available() {
        return;
    }
    let run = run(vec![facts(CALLERS)]);
    assert_eq!(run.closure("cmt.log_cb"), Ok(names(&[])));
    let (status, leaves) = row_of("no_tail", None, Some(run));
    assert_eq!(status, AnalysisStatus::Safe, "{leaves:?}");
    // Without the run's facts the unit's own empty set is refused.
    let (status, leaves) = row_of("no_tail", None, None);
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-member-open")),
        "{leaves:?}"
    );
    // An unread unit (the routes' 36 today) opens the member: refused.
    let unread = Arc::new(RunMemberFacts::new(
        vec![facts(CALLERS)],
        BTreeMap::from([("lj_vm.S".to_owned(), "its preprocessing failed".to_owned())]),
    ));
    let (status, leaves) = row_of("no_tail", None, Some(unread));
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
}

/// A tail actual is not declared, so the call stays refused.
#[test]
fn a_tail_actual_stays_refused() {
    if !clang_available() {
        return;
    }
    let run = run(vec![facts(CALLERS)]);
    let (status, leaves) = row_of("with_tail", None, Some(run));
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        leaves.iter().any(|leaf| leaf
            == "arguments beyond the declared parameters of `cmt_log_print` are outside the resource projection"),
        "{leaves:?}"
    );
}

/// A candidate that releases the context it is handed is refused: the
/// callback is never read as benign.
#[test]
fn an_effectful_candidate_is_refused() {
    if !clang_available() {
        return;
    }
    let releasing = "module contract;

extern fn freeing_log(ctx: ptr<mut, u8>, level: i32, file: ptr<const, u8>, line: i32, msg: ptr<const, u8>) -> unit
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
    let registrar = facts(
        "void freeing_log(void *, int, const char *, int, const char *);\n\
         void reg(struct cmt *c) { c->log_cb = freeing_log; }\n",
    );
    let run = run(vec![registrar, facts(CALLERS)]);
    assert_eq!(run.closure("cmt.log_cb"), Ok(names(&["freeing_log"])));
    let (status, leaves) = row_of("no_tail", Some(releasing), Some(run));
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-effectful")),
        "{leaves:?}"
    );
}

/// chunkio: the setter stores its `void *` formal into the member, which
/// rule 12n opens, so the invocation is refused.
///
/// The repair this card makes: `void (*log_cb)` is spelled `void (*)` by
/// Clang (the declarator's parentheses kept as sugar), and was read as a
/// function-pointer formal, so with no call of the setter recording a
/// function-pointer actual the member closed EMPTY (`Ok({})`, measured
/// before the repair) and a call would have read the callback as never
/// invoked. A `void *` caller (`cio_set_log_callback(ctx, any)`) contributes
/// nothing the closure sees, so the formal must open the member.
#[test]
fn a_member_stored_from_a_void_pointer_formal_is_open() {
    if !clang_available() {
        return;
    }
    let setter = facts(
        "void cio_set_log_callback(struct cio_ctx *ctx, void (*log_cb)) { ctx->options.log_cb = log_cb; }\n\
         void *any;\n\
         void reg(struct cio_ctx *ctx) { cio_set_log_callback(ctx, any); }\n",
    );
    // Card MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL: the store is now an
    // erased formal, and the variable its only call hands it opens it.
    assert!(
        setter.stores["cio_options.log_cb"]
            .iter()
            .all(|flow| format!("{flow:?}").contains("ErasedFormal")),
        "{:?}",
        setter.stores
    );
    // A formal that IS a function pointer still forwards its callers'
    // actuals: the repair opens nothing else.
    let typed = facts(
        "int quiet(struct cio_ctx *, int, const char *, int, char *);\n\
         void set(struct cio_ctx *ctx, int (*cb)(struct cio_ctx *, int, const char *, int, char *)) { ctx->options.log_cb = cb; }\n\
         void reg(struct cio_ctx *ctx) { set(ctx, quiet); }\n",
    );
    assert_eq!(
        run(vec![typed, facts(CALLERS)]).closure("cio_options.log_cb"),
        Ok(names(&["quiet"]))
    );
    let run = run(vec![setter, facts(CALLERS)]);
    let closure = run.closure("cio_options.log_cb");
    assert!(closure.is_err(), "{closure:?}");
    let (status, leaves) = row_of("cio_no_tail", None, Some(run));
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-member-open")),
        "{leaves:?}"
    );
}

/// The missing form: the loader refuses the truthful tail beside the
/// callback clause, so the shipped declarations state no tail.
#[test]
fn the_loader_refuses_a_variadic_tail_beside_a_callback_clause() {
    let with_tail = CMETRICS.replace(
        "    ensures normal resource_callback_member_invoked(",
        "    ensures normal resource_variadic_borrowed_tail();\n    ensures normal resource_callback_member_invoked(",
    );
    assert_ne!(with_tail, CMETRICS);
    let error = load_resource_contract_sources(&BTreeMap::from([(
        "cmetrics/logging.qv".to_owned(),
        with_tail,
    )]))
    .expect_err("a variadic tail beside a callback clause is refused");
    assert!(
        error.contains(
            "a retention clause stands only beside plain parameter and result predicates"
        ),
        "{error}"
    );
}

// Card MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL (rule 12n amended): a
// `void *` setter formal reads every actual its calls hand it.

/// chunkio's setter, as pinned (`chunkio.c:316-319`).
const SETTER: &str = "void cio_set_log_callback(struct cio_ctx *ctx, void (*log_cb)) { ctx->options.log_cb = log_cb; }\n";

/// An identity candidate's declaration (every formal borrowed, no result).
const QUIET: &str = "module contract;

extern fn quiet(ctx: ptr<mut, u8>, level: i32, file: ptr<const, u8>, line: i32, msg: ptr<mut, u8>) -> unit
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

const QUIET_DECL: &str = "int quiet(struct cio_ctx *, int, const char *, int, char *);\n";

fn setter_run(callers: &[&str]) -> Arc<RunMemberFacts> {
    let mut units = vec![facts(SETTER), facts(CALLERS)];
    units.extend(callers.iter().map(|body| facts(body)));
    run(units)
}

/// Fluent Bit's shape closes: `cio_create` hands the setter the member it
/// stores into (`options->log_cb`, the member's own set), and the other
/// callers hand directly named functions, also through a cast, or a null.
#[test]
fn a_void_pointer_setter_formal_closes_over_named_functions() {
    if !clang_available() {
        return;
    }
    let setter = facts(SETTER);
    assert!(
        setter.stores["cio_options.log_cb"]
            .iter()
            .all(|flow| format!("{flow:?}").contains("ErasedFormal")),
        "{:?}",
        setter.stores
    );
    let create = "void cio_create(struct cio_ctx *ctx, struct cio_options *options) \
                  { cio_set_log_callback(ctx, options->log_cb); }\n";
    let named = format!(
        "{QUIET_DECL}void reg(struct cio_ctx *ctx) {{ cio_set_log_callback(ctx, quiet); }}\n\
         void reg2(struct cio_ctx *ctx) {{ cio_set_log_callback(ctx, (void *) quiet); }}\n\
         void reg3(struct cio_ctx *ctx) {{ cio_set_log_callback(ctx, 0); }}\n\
         void opts(struct cio_options *o) {{ o->log_cb = quiet; }}\n"
    );
    let run = setter_run(&[create, &named]);
    assert_eq!(run.closure("cio_options.log_cb"), Ok(names(&["quiet"])));
    // An identity candidate decides the call.
    let (status, leaves) = row_of("cio_no_tail", Some(QUIET), Some(run.clone()));
    assert_eq!(status, AnalysisStatus::Safe, "{leaves:?}");
    // A candidate with no contract is refused.
    let (status, leaves) = row_of("cio_no_tail", None, Some(run));
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-uncontracted")),
        "{leaves:?}"
    );
}

/// Every other actual keeps the set open: a formal, a data pointer, a data
/// member, a call's result, an integer cast; so does an address-taken setter
/// and a written formal.
#[test]
fn a_void_pointer_setter_formal_stays_open_on_any_other_actual() {
    if !clang_available() {
        return;
    }
    let named = format!(
        "{QUIET_DECL}void reg(struct cio_ctx *ctx) {{ cio_set_log_callback(ctx, quiet); }}\n"
    );
    for (shape, caller) in [
        (
            "a formal",
            "void fwd(struct cio_ctx *ctx, void *cb) { cio_set_log_callback(ctx, cb); }\n",
        ),
        (
            "a variable",
            "void *any;\nvoid r(struct cio_ctx *ctx) { cio_set_log_callback(ctx, any); }\n",
        ),
        (
            "a data member",
            "struct holder { void *p; };\n\
             void r(struct cio_ctx *ctx, struct holder *h) { cio_set_log_callback(ctx, h->p); }\n",
        ),
        (
            "a call",
            "void *get(void);\nvoid r(struct cio_ctx *ctx) { cio_set_log_callback(ctx, get()); }\n",
        ),
        (
            "an integer cast",
            "void r(struct cio_ctx *ctx, __SIZE_TYPE__ n) { cio_set_log_callback(ctx, (void *) n); }\n",
        ),
        (
            "an address-taken setter",
            "void (*hold)(struct cio_ctx *, void *) = cio_set_log_callback;\n",
        ),
    ] {
        let run = setter_run(&[&named, caller]);
        let closure = run.closure("cio_options.log_cb");
        assert!(closure.is_err(), "{shape}: {closure:?}");
        let (status, leaves) = row_of("cio_no_tail", Some(QUIET), Some(run));
        assert_ne!(status, AnalysisStatus::Safe, "{shape}: {leaves:?}");
        assert!(
            leaves
                .iter()
                .any(|leaf| leaf.contains("callback-member-open")),
            "{shape}: {leaves:?}"
        );
    }
    // A formal its setter writes no longer holds its callers' actuals.
    let written = facts(
        "void *other;\n\
         void cio_set_log_callback(struct cio_ctx *ctx, void (*log_cb)) { log_cb = other; ctx->options.log_cb = log_cb; }\n",
    );
    let closure = run(vec![written, facts(CALLERS), facts(&named)]).closure("cio_options.log_cb");
    assert!(closure.is_err(), "{closure:?}");
}

/// An unprototyped setter's actuals keep their own types, so every position
/// is recorded: a data pointer handed through it still opens the member.
#[test]
fn an_unprototyped_setter_records_every_actual() {
    if !clang_available() {
        return;
    }
    let text = "struct cio_ctx;\n\
                struct holder { int n; };\n\
                void cio_set_log_callback();\n\
                void r(struct cio_ctx *ctx, struct holder *h) { cio_set_log_callback(ctx, h); }\n";
    let caller = read_unit(
        text,
        &C11TranslationUnit {
            source: text,
            ..Default::default()
        },
    )
    .expect("read");
    assert!(
        caller.erased_calls["cio_set_log_callback"][&1]
            .iter()
            .all(|flow| format!("{flow:?}").contains("Open")),
        "{:?}",
        caller.erased_calls
    );
    let closure = run(vec![facts(SETTER), facts(CALLERS), caller]).closure("cio_options.log_cb");
    assert!(closure.is_err(), "{closure:?}");
}

/// Fluent Bit's candidates are static functions of one name in several
/// units (`log_cb`). Card MEMBER-CLOSURE-DEFINITION-IDENTITY (re-pinned from
/// MEMBER-CLOSURE-VOID-POINTER-SETTER-FORMAL, which opened the member): the
/// run closes over each definition, qualified by its unit's identity, and a
/// unit that is neither has no contract in force for either.
#[test]
fn a_static_candidate_name_of_several_units_closes_by_definition() {
    if !clang_available() {
        return;
    }
    let storage = "static int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) { return 0; }\n\
                   void storage_init(struct cio_options *o) { o->log_cb = log_cb; }\n";
    let fstore = "static int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) { return 1; }\n\
                  void fstore_init(struct cio_options *o) { o->log_cb = log_cb; }\n";
    let one = run(vec![facts(SETTER), facts(CALLERS), facts(storage)]);
    assert_eq!(one.closure("cio_options.log_cb"), Ok(names(&["log_cb"])));
    let (storage_facts, fstore_facts) = (facts(storage), facts(fstore));
    let qualified = |facts: &MemberFacts| format!("log_cb@{}", facts.unit.as_deref().unwrap());
    let expected = BTreeSet::from([qualified(&storage_facts), qualified(&fstore_facts)]);
    let two = run(vec![
        facts(SETTER),
        facts(CALLERS),
        storage_facts,
        fstore_facts,
    ]);
    assert_eq!(two.closure("cio_options.log_cb"), Ok(expected));
    // Even with a contract keyed by the name, neither definition is the
    // name in the deciding unit.
    let (status, leaves) = row_of("cio_no_tail", Some(&quiet_named("log_cb")), Some(two));
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-uncontracted")),
        "{leaves:?}"
    );
}

/// The identity declaration of `quiet`, under another name.
fn quiet_named(name: &str) -> String {
    QUIET.replace("extern fn quiet(", &format!("extern fn {name}("))
}

/// The facts the pre-pass reads: the unit's text preprocessed as the
/// pre-pass preprocesses it (`member_prepass::read_facts`), so the unit's
/// identity is the analysed text's.
fn prepass_facts(text: &str) -> MemberFacts {
    let unit = C11TranslationUnit {
        source: text,
        ..Default::default()
    };
    let preprocessed =
        qcore_c_gateway::legacy_c::preprocess_unrestricted_c11(&unit).expect("preprocessed");
    read_unit(&preprocessed, &unit).unwrap_or_else(|error| panic!("read: {error}\n{text}"))
}

/// The analysed unit's row of `name`.
fn row_in(
    text: &str,
    name: &str,
    run: Option<Arc<RunMemberFacts>>,
) -> (AnalysisStatus, Vec<String>) {
    let contracts = contracts(None);
    let outcome = scoped(run, || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: text,
                ..Default::default()
            },
            name,
            &contracts,
        )
    })
    .expect("analysed");
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("a partial summary")
        }
    };
    let row = &summary.functions[name];
    let leaves = row
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect();
    (row.status, leaves)
}

/// A unit deciding over its own static candidate reads it by name (its
/// in-unit summary) where the run's set names that definition, and is
/// refused while another unit's static of that name is a candidate too.
#[test]
fn the_own_static_definition_decides_and_another_units_does_not() {
    if !clang_available() {
        return;
    }
    let own = format!(
        "{RECORDS}static int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) {{ return 0; }}\n\
         void storage_init(struct cio_options *o) {{ o->log_cb = log_cb; }}\n\
         int cio_no_tail(struct cio_ctx *cio) {{ cio_log_print(cio, 1, \"f.c\", 5, \"no tail\"); return 0; }}\n"
    );
    // Another unit defines a static `log_cb` but stores none: the run's set
    // is this unit's own definition alone.
    let other_defines = "static int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) { return 1; }\n";
    let own_facts = prepass_facts(&own);
    let run_own = run(vec![facts(SETTER), own_facts.clone(), facts(other_defines)]);
    assert_eq!(
        run_own.closure("cio_options.log_cb"),
        Ok(BTreeSet::from([format!(
            "log_cb@{}",
            own_facts.unit.as_deref().unwrap()
        )]))
    );
    let (status, leaves) = row_in(&own, "cio_no_tail", Some(run_own));
    assert_eq!(status, AnalysisStatus::Safe, "{leaves:?}");
    // The other unit stores its own as well: its definition has no contract
    // in force here.
    let other_stores = format!(
        "{other_defines}void fstore_init(struct cio_options *o) {{ o->log_cb = log_cb; }}\n"
    );
    let run_both = run(vec![facts(SETTER), own_facts, facts(&other_stores)]);
    let (status, leaves) = row_in(&own, "cio_no_tail", Some(run_both));
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-uncontracted")),
        "{leaves:?}"
    );
}

/// Card MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION (rule 12n): a function
/// definition without `static` after a visible `static` declaration has
/// internal linkage (C11 6.2.2p4-5). Its designator is qualified as its unit's
/// static (`name@ID`), never `@external`, so a deciding unit with an external
/// contract for that name refuses it; a non-static prototype + definition stays
/// external.
#[test]
fn a_prior_static_declaration_records_internal_linkage_for_definition_identity() {
    if !clang_available() {
        return;
    }
    let prior_static = "static int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s);\n\
                        int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) { return 0; }\n\
                        void storage_init(struct cio_options *o) { o->log_cb = log_cb; }\n";
    let prior_static_extern = "static int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s);\n\
                               extern int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s);\n\
                               int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) { return 2; }\n\
                               void init2(struct cio_options *o) { o->log_cb = log_cb; }\n";
    let prior_static_block_extern = "static int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s);\n\
                                     void note(void) { extern int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s); (void)log_cb; }\n\
                                     int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) { return 3; }\n\
                                     void init3(struct cio_options *o) { o->log_cb = log_cb; }\n";
    let other_static = "static int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) { return 1; }\n";

    let a_facts = facts(prior_static);
    let b_facts = facts(prior_static_extern);
    let c_facts = facts(prior_static_block_extern);
    let other_facts = facts(other_static);
    assert!(
        a_facts.internal.contains("log_cb"),
        "{:?}",
        a_facts.internal
    );
    assert!(
        b_facts.internal.contains("log_cb"),
        "{:?}",
        b_facts.internal
    );
    assert!(
        c_facts.internal.contains("log_cb"),
        "{:?}",
        c_facts.internal
    );

    let id_a = a_facts.unit.as_deref().unwrap().to_owned();
    let id_b = b_facts.unit.as_deref().unwrap().to_owned();
    let id_c = c_facts.unit.as_deref().unwrap().to_owned();
    let closed = run(vec![
        facts(SETTER),
        facts(CALLERS),
        a_facts,
        b_facts,
        c_facts,
        other_facts.clone(),
    ]);
    assert_eq!(
        closed.closure("cio_options.log_cb"),
        Ok(BTreeSet::from([
            format!("log_cb@{id_a}"),
            format!("log_cb@{id_b}"),
            format!("log_cb@{id_c}"),
        ]))
    );
    // A deciding unit with an external contract for `log_cb` must refuse: none
    // of the candidates is `log_cb@external`.
    let (status, leaves) = row_of("cio_no_tail", Some(&quiet_named("log_cb")), Some(closed));
    assert_ne!(status, AnalysisStatus::Safe, "{leaves:?}");
    assert!(
        leaves
            .iter()
            .any(|leaf| leaf.contains("callback-uncontracted")),
        "{leaves:?}"
    );

    // Negative control: an external prototype + definition without `static`
    // stays external (`log_cb@external`) and resolves against an external
    // contract in a deciding unit that defines no static `log_cb`.
    let external = "int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s);\n\
                    int log_cb(struct cio_ctx *c, int l, const char *f, int n, char *s) { return 0; }\n\
                    void ext_init(struct cio_options *o) { o->log_cb = log_cb; }\n";
    let ext_facts = facts(external);
    assert!(
        !ext_facts.internal.contains("log_cb"),
        "{:?}",
        ext_facts.internal
    );
    let ext_run = run(vec![facts(SETTER), facts(CALLERS), ext_facts, other_facts]);
    assert_eq!(
        ext_run.closure("cio_options.log_cb"),
        Ok(names(&["log_cb@external"]))
    );
    let (status, leaves) = row_of("cio_no_tail", Some(&quiet_named("log_cb")), Some(ext_run));
    assert_eq!(status, AnalysisStatus::Safe, "{leaves:?}");
}

/// Card MEMBER-CLOSURE-INTERNAL-BY-PRIOR-DECLARATION (rule 12n): a helper
/// function made internal by a prior `static` declaration scopes its `Formal`
/// to its own unit, so an external call to a same-named helper in another unit
/// does not contribute its actuals; without the prior `static`, the formal is
/// external and collects actuals from both units.
#[test]
fn a_prior_static_declaration_narrows_formal_scoping_to_its_unit() {
    if !clang_available() {
        return;
    }
    let internal_helper = format!(
        "{QUIET_DECL}\
         static void set_cb(struct cio_options *o, int (*cb)(struct cio_ctx *, int, const char *, int, char *));\n\
         void set_cb(struct cio_options *o, int (*cb)(struct cio_ctx *, int, const char *, int, char *)) {{ o->log_cb = cb; }}\n\
         void reg(struct cio_options *o) {{ set_cb(o, quiet); }}\n"
    );
    let external_helper = format!(
        "{QUIET_DECL}\
         void set_cb(struct cio_options *o, int (*cb)(struct cio_ctx *, int, const char *, int, char *));\n\
         void set_cb(struct cio_options *o, int (*cb)(struct cio_ctx *, int, const char *, int, char *)) {{ o->log_cb = cb; }}\n\
         void reg(struct cio_options *o) {{ set_cb(o, quiet); }}\n"
    );
    let other_unit = "int foreign_cb(struct cio_ctx *, int, const char *, int, char *);\n\
                      void set_cb(struct cio_options *o, int (*cb)(struct cio_ctx *, int, const char *, int, char *));\n\
                      void other_reg(struct cio_options *o) { set_cb(o, foreign_cb); }\n";

    let narrowed = run(vec![facts(&internal_helper), facts(other_unit)]);
    assert_eq!(
        narrowed.closure("cio_options.log_cb"),
        Ok(names(&["quiet"]))
    );

    let wide = run(vec![facts(&external_helper), facts(other_unit)]);
    assert_eq!(
        wide.closure("cio_options.log_cb"),
        Ok(names(&["foreign_cb", "quiet"]))
    );
}
