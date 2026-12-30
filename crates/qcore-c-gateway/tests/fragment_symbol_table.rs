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

//! Card FRAGMENT-SYMBOL-TABLE: a positive and a negative control per symbol
//! kind, binding and open cause; digests; and the report's independence.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use qcore_c_gateway::audit_ir_store::MAX_OBJECT_BYTES;
use qcore_c_gateway::fragment_symbol_link::{
    StaysUndefined, UndefinedAfterLink, undefined_after_link,
};
use qcore_c_gateway::fragment_symbols::{
    Access, Binding, DefinitionForm, OpenCause, Operand, Symbol, SymbolKind, SymbolTable,
    UnitSymbols, WaitingObligationFamily, Waits,
};
use qcore_c_gateway::function_fragment::{
    BinaryFragmentStore, UnitFragmentManifest, extract_prepared_unit, extract_source_unit,
};
use qcore_c_gateway::function_linker::{
    ExternalLinkPremise, LinkAuditReport, LinkContext, link_audit, link_context_from_manifests,
};
use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, CCompilerDialect, LegacyFunctionScope, prepare_translation_unit,
};
use qcore_schemas::contract::{
    ContractTrust, PendingHumanReview, ResourceContracts, ResourceFunctionContract,
    ResourceParameterMode,
};
use qcore_schemas::verdict::Verdict;

struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("qcore_fragment_symbols_{}_{next}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn store(&self) -> BinaryFragmentStore {
        BinaryFragmentStore::new(&self.0, MAX_OBJECT_BYTES).unwrap()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn extract(store: &BinaryFragmentStore, label: &str, source: &str) -> UnitFragmentManifest {
    let contracts = ResourceContracts::default();
    let dialect = CCompilerDialect::C11;
    let receipt = extract_source_unit(store, label, label, source, dialect, &contracts).unwrap();
    store.read_manifest(&receipt.manifest_id).unwrap()
}

/// Extract through preprocessing and the Clang-typed audit with explicit contracts.
fn extract_typed_with_contracts(
    store: &BinaryFragmentStore,
    label: &str,
    source: &str,
    contracts: &ResourceContracts,
) -> UnitFragmentManifest {
    let prepared = prepare_translation_unit(&C11TranslationUnit {
        source,
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    });
    let receipt = extract_prepared_unit(store, prepared, label, "task", contracts).unwrap();
    store.read_manifest(&receipt.manifest_id).unwrap()
}

/// Extract through preprocessing and the Clang-typed audit.
fn extract_typed(store: &BinaryFragmentStore, label: &str, source: &str) -> UnitFragmentManifest {
    extract_typed_with_contracts(store, label, source, &ResourceContracts::default())
}

fn manifest(source: &str) -> UnitFragmentManifest {
    let scratch = Scratch::new();
    let store = scratch.store();
    let manifest = extract(&store, "unit.c", source);
    // The manifest's copy is the fragment's own table.
    for entry in &manifest.functions {
        let fragment = store.read_function(&entry.fragment_id).unwrap();
        assert_eq!(fragment.symbols, entry.symbols);
    }
    manifest
}

fn entry<'m>(manifest: &'m UnitFragmentManifest, function: &str) -> &'m SymbolTable {
    let entries = &manifest.functions;
    let entry = entries.iter().find(|entry| entry.function == function);
    &entry
        .unwrap_or_else(|| panic!("no fragment {function}"))
        .symbols
}

/// The table of `f`, which must have been read.
fn table(source: &str) -> SymbolTable {
    let table = entry(&manifest(source), "f").clone();
    assert!(
        !causes(&table).contains(&OpenCause::UnitUnread),
        "{source}: {:?}",
        table.open
    );
    table
}

fn causes(table: &SymbolTable) -> Vec<OpenCause> {
    table.open.iter().map(|mark| mark.cause).collect()
}

/// `name: access operand` of every undefined symbol's sites.
fn undefined(table: &SymbolTable) -> Vec<String> {
    let mut rows = Vec::new();
    for used in &table.undefined {
        for site in &used.uses {
            let (access, operand) = (site.access, site.operand);
            rows.push(format!("{}: {access:?} {operand:?}", used.symbol));
        }
    }
    rows
}

fn kind_of(table: &SymbolTable, name: &str) -> Option<SymbolKind> {
    let undefined = table.undefined.iter().map(|used| &used.symbol);
    let defined = table.defined.iter().map(|definition| &definition.symbol);
    let mut symbols = undefined.chain(defined);
    symbols
        .find(|symbol| symbol.to_string() == name)
        .map(Symbol::kind)
}

#[test]
fn a_function_is_undefined_until_the_fragment_defines_it() {
    let read = table("int ext(int);\nint f(int x) {\n  return ext(x);\n}\n");
    assert_eq!(undefined(&read), ["ext: Call Callee"]);
    let used = &read.undefined[0];
    assert_eq!(
        (used.binding, used.defined_in_unit),
        (Binding::External, false)
    );
    let site = &used.uses[0];
    assert_eq!((site.line, site.column, site.source_line), (3, 10, 3));
    assert_eq!(kind_of(&read, "ext"), Some(SymbolKind::Function));
    assert!(SymbolKind::ALL.iter().all(|kind| read.complete_for(*kind)));

    // Negative: its own recursion, and a parameter that hides the name.
    let own = table("int f(int x) { return x ? f(x - 1) : 0; }");
    assert!(own.undefined.is_empty());
    assert_eq!(own.defined[0].uses.len(), 1);
    let hidden = table("int ext(int);\nint f(int (*ext)(int)) { return ext(1); }");
    assert!(hidden.undefined.is_empty());
    assert_eq!(causes(&hidden), [OpenCause::ComputedCall]);
    assert!(!hidden.complete_for(SymbolKind::Function));
    assert!(hidden.complete_for(SymbolKind::RecordField));

    // Another fragment of the unit defines it; a name used as a value counts.
    let unit = "static int h(int x) { return x; }\nint f(int x) { int (*p)(int) = h; return h(x) + (p != 0); }";
    let read = table(unit);
    assert_eq!(
        undefined(&read),
        ["h: Address Initializer", "h: Call Callee"]
    );
    assert_eq!(read.undefined[0].binding, Binding::Internal);
    assert!(read.undefined[0].defined_in_unit);
}

#[test]
fn a_function_reached_without_a_call_expression_is_listed() {
    let cleanup =
        "void done(int *p);\nint f(void) { __attribute__((cleanup(done))) int x = 0; return x; }";
    assert_eq!(undefined(&table(cleanup)), ["done: Call Cleanup"]);
    let pointer =
        "void on(void);\nvoid reg(void (*cb)(void));\nvoid f(void) { reg(on); (*on)(); (&on)(); }";
    assert_eq!(
        undefined(&table(pointer)),
        [
            "on: Address Argument(0)",
            "on: Call Callee",
            "on: Call Callee",
            "reg: Call Callee"
        ]
    );
}

#[test]
fn a_global_is_listed_and_an_automatic_or_unevaluated_one_is_not() {
    let read = table(
        "extern int g; extern int a[4];\nint f(int i) { g += 1; g = 2; return a[i] + *a + (&g != 0); }",
    );
    assert_eq!(
        undefined(&read),
        [
            "a: Read Element",
            "a: Read Element",
            "g: ReadWrite AssignTarget",
            "g: Write AssignTarget",
            "g: Address Other"
        ]
    );
    assert_eq!(kind_of(&read, "g"), Some(SymbolKind::Global));
    // A store to a global does not define it.
    assert!(
        read.defined
            .iter()
            .all(|d| d.symbol.kind() == SymbolKind::Function)
    );

    for source in [
        "extern int g;\nint f(void) { int g = 1; return g; }",
        "extern int g;\nint f(void) { return (int)sizeof(g); }",
        "extern int g; extern int h;\nint f(void) { return _Generic(g, int: 1, default: h); }",
    ] {
        assert!(table(source).undefined.is_empty(), "{source}");
    }
    // A block-scope `extern` is the unit's external object; a block-scope
    // `static` is defined by its fragment.
    let read = table("int f(void) { extern int g; return g; }");
    assert_eq!(undefined(&read), ["g: Read ReturnValue"]);
    let read = table("int f(void) { static int n = 0; return ++n; }");
    assert!(read.undefined.is_empty());
    let own = &read.defined[1];
    assert_eq!(
        (own.symbol.to_string().as_str(), own.uses.len()),
        ("f::n", 1)
    );
    assert_eq!(own.binding, Binding::Internal);
}

#[test]
fn a_place_names_a_field_of_a_type_and_a_store_never_hides_a_read() {
    let record = "struct T { int a; int b; };\n";
    let read = table(&format!(
        "{record}int f(struct T *p, struct T *q) {{ p->a = 1; return q->a + p->b; }}"
    ));
    // `p` and `q` are two objects of one type: one place, and its store in
    // `*p` leaves the read of `*q` undefined.
    assert_eq!(
        undefined(&read),
        ["struct T.a: Read Other", "struct T.b: Read Other"]
    );
    assert_eq!(kind_of(&read, "struct T.a"), Some(SymbolKind::RecordField));
    let store = &read.defined[1];
    assert_eq!(store.symbol.to_string(), "struct T.a");
    assert_eq!(
        (store.form, store.binding),
        (DefinitionForm::Store, Binding::NotLinked)
    );
    assert_eq!(store.uses[0].access, Access::Write);

    // Negative: only stored; and a local of the field's name.
    let stored = table(&format!("{record}void f(struct T *p) {{ p->a = 1; }}"));
    assert!(stored.undefined.is_empty());
    let local = table(&format!("{record}int f(int a) {{ return a; }}"));
    assert!(local.undefined.is_empty() && local.defined.len() == 1);

    // A compound assignment reads too; a store into part of a field does not
    // define the field.
    let parts = "struct I { int z; }; struct T { int a; struct I in; int v[3]; };\n";
    let read = table(&format!(
        "{parts}void f(struct T *p, int i) {{ p->a += 1; p->in.z = 1; p->v[i] = 2; (*p).a--; }}"
    ));
    assert_eq!(
        undefined(&read),
        [
            "struct T.a: ReadWrite AssignTarget",
            "struct T.a: ReadWrite AssignTarget",
            "struct T.in: Write MemberBase",
            "struct T.v: Write Element"
        ]
    );
    assert_eq!(kind_of(&read, "struct I.z"), Some(SymbolKind::RecordField));
    assert!(
        read.complete_for(SymbolKind::RecordField),
        "{:?}",
        read.open
    );
}

#[test]
fn a_record_is_named_by_its_tag_its_typedef_or_its_place() {
    let read = table(
        "typedef struct { int k; } Anon; struct T { struct { int in; }; struct { int q; } sub; int bf : 3; };\n\
         static struct { int s; } only;\n\
         int f(Anon *a, struct T *t) { struct T { int own; } l; l.own = 1; return a->k + t->in + t->sub.q + t->bf + only.s + l.own; }",
    );
    let names: Vec<String> = read
        .undefined
        .iter()
        .map(|u| u.symbol.to_string())
        .collect();
    assert_eq!(
        names,
        [
            "only",
            "(type of only).s",
            "(type of struct T.sub).q",
            "Anon.k",
            "f::struct T.own",
            "struct T.bf",
            "struct T.in",
            "struct T.sub"
        ]
    );
    assert!(read.undefined.iter().any(|used| matches!(
        &used.symbol,
        Symbol::Field(place) if place.field == "bf" && place.bit_field
    )));
}

#[test]
fn a_callback_slot_is_a_function_pointer_in_a_field_or_an_object() {
    let types = "typedef void fn(int); typedef void (*cb)(int);\n\
                 struct S { void (*plain)(int); fn *named; cb alias; cb many[2]; int (*row)[4]; int n; };\n\
                 extern cb hook;\n";
    let read = table(&format!(
        "{types}void f(struct S *s) {{ s->plain(1); (*s->named)(2); s->alias(3); hook(4); }}"
    ));
    for name in ["struct S.plain", "struct S.named", "struct S.alias", "hook"] {
        assert_eq!(
            kind_of(&read, name),
            Some(SymbolKind::CallbackSlot),
            "{name}"
        );
    }
    assert!(
        undefined(&read)
            .iter()
            .all(|row| row.ends_with("Call Callee"))
    );
    assert!(
        read.complete_for(SymbolKind::CallbackSlot),
        "{:?}",
        read.open
    );

    // The type makes the slot, called or not; other fields are not slots.
    let read = table(&format!(
        "{types}int f(struct S *s, cb c) {{ s->alias = c; return s->plain != 0 && s->named != 0 && s->row != 0 && s->n; }}"
    ));
    assert_eq!(
        kind_of(&read, "struct S.alias"),
        Some(SymbolKind::CallbackSlot)
    );
    assert_eq!(
        kind_of(&read, "struct S.plain"),
        Some(SymbolKind::CallbackSlot)
    );
    assert_eq!(
        kind_of(&read, "struct S.named"),
        Some(SymbolKind::CallbackSlot)
    );
    assert_eq!(
        kind_of(&read, "struct S.row"),
        Some(SymbolKind::RecordField)
    );
    assert_eq!(kind_of(&read, "struct S.n"), Some(SymbolKind::RecordField));

    // One of several slots: the array is named, the target is not.
    let read = table(&format!(
        "{types}void f(struct S *s, int i) {{ s->many[i](1); }}"
    ));
    assert_eq!(
        kind_of(&read, "struct S.many"),
        Some(SymbolKind::CallbackSlot)
    );
    assert_eq!(causes(&read), [OpenCause::ComputedCall]);
}

#[test]
fn each_binding_clang_shows_is_kept_apart() {
    let unit = manifest(
        "int ext(void); int weak_use(void) __attribute__((weak));\n\
         static int first(void); int first(void) { return 1; }\n\
         int strong = 1; int tentative; int common __attribute__((common)); static int own = 2;\n\
         int weak_def(void) __attribute__((weak)); int weak_def(void) { return 1; }\n\
         inline int only_inline(void) { return 1; }\n\
         inline int also_external(void) { return 1; } extern int also_external(void);\n\
         int named(void) __asm__(\"other_name\");\n\
         int f(void) { return ext() + weak_use() + first() + own + only_inline() + named() + __builtin_abs(tentative); }",
    );
    let defined: BTreeMap<String, Binding> = unit
        .unit_symbols
        .defined
        .iter()
        .map(|d| (d.symbol.to_string(), d.binding))
        .collect();
    let expected = [
        ("also_external", Binding::External),
        ("common", Binding::Common),
        ("f", Binding::External),
        // The first declaration's `static` holds for the definition.
        ("first", Binding::Internal),
        ("only_inline", Binding::InlineOnly),
        ("own", Binding::Internal),
        ("strong", Binding::External),
        ("tentative", Binding::ExternalOrCommon),
        ("weak_def", Binding::Weak),
    ];
    assert_eq!(
        defined,
        expected.map(|(name, b)| (name.to_owned(), b)).into()
    );
    let read = entry(&unit, "f");
    let used = |name: &str| {
        read.undefined
            .iter()
            .find(|u| u.symbol.to_string() == name)
            .unwrap()
    };
    assert_eq!(used("ext").binding, Binding::External);
    assert_eq!(used("weak_use").binding, Binding::Weak);
    assert_eq!(used("__builtin_abs").binding, Binding::Compiler);
    assert!(
        used("named")
            .link_name
            .as_deref()
            .unwrap()
            .contains("other_name")
    );
}

/// Per cause: a body that has it, and one like it that does not.
#[test]
fn every_open_cause_is_marked_and_only_where_it_stands() {
    let prelude = "struct T { int a; struct { int z; } sub; }; union U { int i; float r; }; struct V { int n; union U u; struct T t; };\n\
                   int ext(int); void sink(void *p);\n\
                   extern struct { int hid; } mk(void);\n";
    for (cause, with, without) in [
        (
            OpenCause::InlineAssembly,
            "int f(int x) { __asm__(\"nop\"); return x; }",
            "int f(int x) { return x; }",
        ),
        (
            OpenCause::ComputedCall,
            "int f(int x, int (*p)(int)) { return (x ? p : ext)(x); }",
            "int f(int x, int (*p)(int)) { return ext(x) + (p != 0); }",
        ),
        (
            OpenCause::Union,
            "int f(struct V *v) { return v->u.i; }",
            "int f(struct V *v) { return v->n; }",
        ),
        (
            OpenCause::PointerCast,
            "int f(void *p) { return ((struct T *)p)->a; }",
            "int f(struct T *p) { return ((const struct T *)p)->a; }",
        ),
        (
            OpenCause::PointerCast,
            "void f(struct T *p) { sink(p); }",
            "void f(int *p) { sink(p); }",
        ),
        (
            OpenCause::UnnamedPlace,
            "int f(struct T *p) { int *q = &p->a; return *q; }",
            "int f(struct T *p) { int *q = &p->a; return q != 0; }",
        ),
        (
            OpenCause::UnnamedPlace,
            "void f(int *q, int i) { q[i] = 1; }",
            "int f(int i) { int q[2] = { 1, 2 }; return q[i]; }",
        ),
        (
            OpenCause::WholeRecord,
            "void f(struct T *p, struct T *q) { *p = *q; }",
            "void f(struct T *p, struct T *q) { p->a = q->a; }",
        ),
        (
            OpenCause::WholeRecord,
            "int f(void) { struct T t = { .a = 1 }; return t.a; }",
            "int f(void) { struct T t = { .a = 1, .sub = { 2 } }; return t.a; }",
        ),
        (
            OpenCause::WholeRecord,
            "struct T f(struct T *p) { return *p; }",
            "struct T *f(struct T *p) { return p; }",
        ),
        (
            OpenCause::OffsetOf,
            "int f(void) { return (int)__builtin_offsetof(struct T, a); }",
            "int f(void) { return (int)sizeof(struct T); }",
        ),
        (
            OpenCause::UnnamedRecord,
            "int f(void) { return mk().hid; }",
            "int f(struct T *p) { return p->sub.z; }",
        ),
        (
            OpenCause::VariableArrayBound,
            "int f(int n) { int v[ext(n)]; v[0] = 1; return v[0]; }",
            "int f(int n) { int v[4]; v[0] = ext(n); return v[0]; }",
        ),
        (
            OpenCause::VariableArrayBound,
            "int f(int n, int v[ext(n)]) { return n; }",
            "int f(int n, int v[static 4]) { return n; }",
        ),
        (
            OpenCause::Attribute,
            "int f(int n) { int v __attribute__((annotate(\"x\"))) = n; return v; }",
            "int f(int n) { int v __attribute__((aligned(16))) = n; return v; }",
        ),
        (
            OpenCause::UnsupportedNode,
            "int f(void *p) { return ((struct { int cast_only; } *)p)->cast_only; }",
            "int f(struct T *p) { return p->a; }",
        ),
        // A directive that no body expands: the text it hid is not known.
        (
            OpenCause::Preprocessor,
            "#if 0\nint g;\n#endif\nint f(void) { return 1; }",
            "#pragma STDC FP_CONTRACT OFF\nint f(void) { return 1; }",
        ),
        (
            OpenCause::Preprocessor,
            "#define ONE 1\nint f(void) { return ONE; }",
            "#pragma STDC FP_CONTRACT OFF\nint f(void) { return 1; }",
        ),
    ] {
        let marked = table(&format!("{prelude}{with}"));
        assert!(
            causes(&marked).contains(&cause),
            "{cause:?}: {with}: {:?}",
            marked.open
        );
        for kind in SymbolKind::ALL {
            assert!(
                !cause.affects(kind) || !marked.complete_for(kind),
                "{cause:?}"
            );
        }
        let clear = table(&format!("{prelude}{without}"));
        assert!(
            !causes(&clear).contains(&cause),
            "{cause:?}: {without}: {:?}",
            clear.open
        );
    }
}

#[test]
fn a_unit_clang_rejects_keeps_its_callee_names_and_is_open_for_every_kind() {
    let unit = manifest("int f(int x) { undeclared_type y; return ext(x); }");
    let read = entry(&unit, "f");
    assert_eq!(causes(read), [OpenCause::UnitUnread]);
    assert_eq!(undefined(read), ["ext: Call Callee"]);
    for kind in SymbolKind::ALL {
        assert!(!read.complete_for(kind) && !unit.unit_symbols.complete_for(kind));
    }
    // Negative: the same body with its declarations is read.
    let read = table(
        "int ext(int); typedef int undeclared_type;\nint f(int x) { undeclared_type y; return ext(x); }",
    );
    assert!(read.open.is_empty());

    // A unit that does not preprocess has no fragment to carry a mark.
    let scratch = Scratch::new();
    let failed = extract_typed(
        &scratch.store(),
        "bad.c",
        "#error no\nint f(void) { return 0; }",
    );
    assert!(failed.functions.is_empty() && failed.preprocessing_error.is_some());
    assert!(!failed.unit_symbols.complete_for(SymbolKind::Function));
    let report = report(&[failed], &ExternalLinkPremise::default());
    assert!(report.complete.values().all(|complete| !complete));
}

#[test]
fn the_unit_lists_file_scope_uses_and_the_bodies_no_fragment_owns() {
    let unit = manifest(
        "struct ops { void (*init)(void); int n; int spare; };\nvoid start(void); extern int limit;\n\
         struct ops table = { .init = start, .n = 3 };\nint *where = &limit;\nint f(void) { return table.n; }",
    );
    let scope = &unit.unit_symbols.file_scope;
    assert_eq!(
        undefined(scope),
        ["start: Address Initializer", "limit: Address Initializer"]
    );
    let stores: Vec<String> = scope.defined.iter().map(|d| d.symbol.to_string()).collect();
    assert_eq!(stores, ["struct ops.n", "struct ops.init"]);
    assert_eq!(causes(scope), [OpenCause::WholeRecord]);

    // A header's inline function is no fragment of the unit; what it uses is
    // still listed, and only when something reaches it.
    let scratch = Scratch::new();
    let header = scratch.0.join("inline.h");
    std::fs::write(
        &header,
        "int deep(int);\nstatic inline int used(int x) { return deep(x); }\n\
         static inline int idle(int x) { return deep(x); }\n",
    )
    .unwrap();
    let include = format!(
        "#include \"{}\"\nint f(int x) {{ return used(x); }}\n",
        header.display().to_string().replace('\\', "/")
    );
    let unit = extract_typed(&scratch.store(), "main.c", &include);
    assert_eq!(unit.functions.len(), 1);
    let symbols = &unit.unit_symbols;
    assert_eq!(symbols.unextracted.len(), 1);
    assert_eq!(symbols.unextracted[0].0, "used");
    assert_eq!(undefined(&symbols.unextracted[0].1), ["deep: Call Callee"]);
    assert_eq!(symbols.unreached, 1);
    // The use site of the unit's own text keeps its source line.
    let site = &entry(&unit, "f").undefined[0].uses[0];
    assert_eq!(site.source_line, 2);
    assert_ne!(site.line, 2);
}

#[test]
fn a_unit_level_alias_or_assembly_opens_the_definitions() {
    for (cause, source) in [
        (
            OpenCause::InlineAssembly,
            "__asm__(\".globl other\");\nint f(void) { return 0; }",
        ),
        #[cfg(not(target_vendor = "apple"))]
        (
            OpenCause::Attribute,
            "int real(void) { return 0; }\nint f(void) __attribute__((alias(\"real\")));",
        ),
    ] {
        let unit = manifest(source);
        let found: Vec<_> = unit
            .unit_symbols
            .open
            .iter()
            .map(|mark| mark.cause)
            .collect();
        assert_eq!(found, [cause], "{source}");
        assert!(!unit.unit_symbols.complete_for(SymbolKind::Function));
    }
    assert!(
        manifest("int f(void) { return 0; }")
            .unit_symbols
            .open
            .is_empty()
    );
}

#[test]
fn a_use_site_names_the_obligation_the_typed_audit_names() {
    let scratch = Scratch::new();
    let unit = extract_typed(
        &scratch.store(),
        "main.c",
        "int plain(int x) { return x; }\nvoid *make(void); void take(void *p); extern int g;\n\
         int safe(int x) { return plain(x); }\nint waits(void) { void *p = make(); take(p); return g; }",
    );
    let safe = entry(&unit, "safe");
    assert_eq!(safe.undefined[0].uses[0].waits, Waits::Nothing);
    let waits = entry(&unit, "waits");
    let of = |name: &str| {
        let used = waits
            .undefined
            .iter()
            .find(|u| u.symbol.to_string() == name);
        used.unwrap().uses[0].waits.clone()
    };
    let Waits::Obligations(waiting) = of("make") else {
        panic!("no obligation for make: {waits:?}");
    };
    assert!(waits.obligations[waiting[0] as usize].contains("`make`"));
    // No diagnostic names `g`: it is not claimed that nothing waits for it.
    assert_eq!(of("g"), Waits::Unattributed);
}

#[test]
fn structured_waiting_obligations_cover_refusal_families_and_leave_symbol_free_unattributed() {
    let scratch = Scratch::new();
    let store = scratch.store();

    // 1. CallRefusal + HeldCall (review-held contract).
    let mut contracts = ResourceContracts::default();
    contracts.set_pending_review(BTreeMap::from([(
        "held_api".to_owned(),
        PendingHumanReview {
            trust: ContractTrust::PendingHumanReview,
            module: "test".to_owned(),
            contract: ResourceFunctionContract::default(),
            deferrals: Vec::new(),
        },
    )]));
    let call_unit = extract_typed_with_contracts(
        &store,
        "calls.c",
        "void *ext_alloc(__SIZE_TYPE__ n);\n\
         void held_api(void *p);\n\
         void run_calls(__SIZE_TYPE__ n) {\n\
             void *p = ext_alloc(n);\n\
             held_api(p);\n\
         }\n",
        &contracts,
    );
    let run_calls_entry = call_unit
        .functions
        .iter()
        .find(|f| f.function == "run_calls")
        .unwrap();
    let run_calls_frag = store.read_function(&run_calls_entry.fragment_id).unwrap();
    let audit = run_calls_frag.typed_audit.as_ref().unwrap();
    assert!(audit.waiting_obligations.iter().any(|r| {
        r.family == WaitingObligationFamily::CallRefusal
            && r.symbol == "ext_alloc"
            && !r.is_place
            && r.line > 0
            && r.source_line == 4
    }));
    assert!(audit.waiting_obligations.iter().any(|r| {
        r.family == WaitingObligationFamily::HeldCall
            && r.symbol == "held_api"
            && !r.is_place
            && r.line > 0
            && r.source_line == 5
    }));
    for callee in ["ext_alloc", "held_api"] {
        let used = run_calls_entry
            .symbols
            .undefined
            .iter()
            .find(|u| u.symbol.to_string() == callee)
            .unwrap();
        assert!(
            matches!(used.uses[0].waits, Waits::Obligations(ref ids) if !ids.is_empty()),
            "expected attributed obligation for {callee}: {:?}",
            used.uses[0].waits
        );
    }

    // 2. UnknownAlias (unresolved global handle passed to a non-null release).
    let mut alias_contracts = ResourceContracts::default();
    alias_contracts.insert_contract(
        "release_ptr",
        ResourceFunctionContract {
            parameters: vec![ResourceParameterMode::Released { nullable: false }],
            ..ResourceFunctionContract::default()
        },
    );
    let alias_unit = extract_typed_with_contracts(
        &store,
        "alias.c",
        "extern void *g_handle;\n\
         void release_ptr(void *p);\n\
         void drop_global(void) {\n\
             release_ptr(g_handle);\n\
         }\n",
        &alias_contracts,
    );
    let drop_entry = alias_unit
        .functions
        .iter()
        .find(|f| f.function == "drop_global")
        .unwrap();
    let drop_frag = store.read_function(&drop_entry.fragment_id).unwrap();
    let drop_audit = drop_frag.typed_audit.as_ref().unwrap();
    assert!(
        drop_audit.waiting_obligations.iter().any(|r| {
            r.family == WaitingObligationFamily::UnknownAlias
                && r.symbol == "g_handle"
                && !r.is_place
                && r.source_line == 4
        }),
        "expected UnknownAlias record for g_handle: {:?}",
        drop_audit.waiting_obligations
    );
    let g_handle = drop_entry
        .symbols
        .undefined
        .iter()
        .find(|u| u.symbol.to_string() == "g_handle")
        .unwrap();
    assert!(matches!(
        g_handle.uses[0].waits,
        Waits::Obligations(ref ids) if !ids.is_empty()
    ));

    // 3. IndirectAccess (store of an owned handle into a struct field + callback
    //    slot call; neither names its field in the refusal prose).
    let mut indirect_contracts = ResourceContracts::default();
    indirect_contracts.insert_contract(
        "make_ptr",
        ResourceFunctionContract {
            result: qcore_schemas::contract::ResourceReturnMode::Owned { nullable: false },
            ..ResourceFunctionContract::default()
        },
    );
    let indirect_unit = extract_typed_with_contracts(
        &store,
        "indirect.c",
        "struct Box { void *ptr; }; void *make_ptr(void);\n\
         struct Runner { void (*run)(int); };\n\
         void write_field(struct Box *b, int i) {\n\
             void *p = make_ptr(); b[i].ptr = p;\n\
         }\n\
         void invoke_slot(struct Runner *r) {\n\
             r->run(1);\n\
         }\n",
        &indirect_contracts,
    );
    let wf_entry = indirect_unit
        .functions
        .iter()
        .find(|f| f.function == "write_field")
        .unwrap();
    let wf_frag = store.read_function(&wf_entry.fragment_id).unwrap();
    let wf_audit = wf_frag.typed_audit.as_ref().unwrap();
    assert!(
        wf_audit.waiting_obligations.iter().any(|r| {
            r.family == WaitingObligationFamily::IndirectAccess
                && r.symbol == "ptr"
                && r.is_place
                && r.source_line == 4
        }),
        "expected IndirectAccess record for ptr: {:?} (diags={:?})",
        wf_audit.waiting_obligations,
        wf_audit.diagnostics
    );
    assert!(wf_entry.symbols.sites().any(|(sym, site)| {
        sym.to_string() == "struct Box.ptr"
            && matches!(site.waits, Waits::Obligations(ref ids) if !ids.is_empty())
    }));

    let inv_entry = indirect_unit
        .functions
        .iter()
        .find(|f| f.function == "invoke_slot")
        .unwrap();
    let inv_frag = store.read_function(&inv_entry.fragment_id).unwrap();
    let inv_audit = inv_frag.typed_audit.as_ref().unwrap();
    assert!(
        inv_audit.waiting_obligations.iter().any(|r| {
            r.family == WaitingObligationFamily::IndirectAccess
                && r.symbol == "run"
                && r.is_place
                && r.source_line == 7
        }),
        "expected IndirectAccess record for run: {:?}",
        inv_audit.waiting_obligations
    );
    assert!(inv_entry.symbols.sites().any(|(sym, site)| {
        sym.to_string() == "struct Runner.run"
            && matches!(site.waits, Waits::Obligations(ref ids) if !ids.is_empty())
    }));

    // 4. Negative control: refusals without a symbol stay unattributed.
    let neg_unit = extract_typed(
        &store,
        "negative.c",
        "extern int g_val;\n\
         int deref_only(int x) {\n\
             void *lbl = &&L;\n\
             if (x) { goto *lbl; }\n\
             L: return g_val;\n\
         }\n\
         int asm_only(void) {\n\
             __asm__ volatile(\"\" ::: \"memory\");\n\
             return g_val;\n\
         }\n",
    );
    for fn_name in ["deref_only", "asm_only"] {
        let fn_entry = neg_unit
            .functions
            .iter()
            .find(|f| f.function == fn_name)
            .unwrap();
        let fn_frag = store.read_function(&fn_entry.fragment_id).unwrap();
        let fn_audit = fn_frag.typed_audit.as_ref().unwrap();
        assert_eq!(fn_audit.verdict, Verdict::Unknown, "{fn_name}");
        assert!(
            fn_audit.waiting_obligations.is_empty(),
            "{fn_name} should record no waiting obligations: {:?}",
            fn_audit.waiting_obligations
        );
        assert!(
            fn_entry.symbols.obligations.is_empty(),
            "{fn_name} should attribute no obligations"
        );
        let g_val = fn_entry
            .symbols
            .undefined
            .iter()
            .find(|u| u.symbol.to_string() == "g_val")
            .unwrap();
        assert_eq!(g_val.uses[0].waits, Waits::Unattributed, "{fn_name}");
    }
}

const HELPER: &str = "int helper_ok(int x) { return x + 1; }\nint shared = 1;\n";
const CALLER: &str = "int helper_ok(int x);\nextern int shared;\nstruct T { int a; };\n\
                      int caller_fn(int y) { return helper_ok(y); }\n\
                      int reader(struct T *t) { return shared + t->a; }\n";

fn pair(scratch: &Scratch) -> (Vec<UnitFragmentManifest>, ExternalLinkPremise) {
    let store = scratch.store();
    let units = vec![
        extract(&store, "helper.c", HELPER),
        extract(&store, "caller.c", CALLER),
    ];
    let names = ["helper_ok", "shared"].map(|name| (name.to_owned(), "helper.c".to_owned()));
    let premise = ExternalLinkPremise {
        premise: "test".to_owned(),
        homes: names.into(),
    };
    (units, premise)
}

fn report(units: &[UnitFragmentManifest], premise: &ExternalLinkPremise) -> UndefinedAfterLink {
    let context = link_context_from_manifests(units, true);
    undefined_after_link(units, &ResourceContracts::default(), premise, &context)
}

fn reason(report: &UndefinedAfterLink, symbol: &str) -> Option<StaysUndefined> {
    let row = report.undefined.iter().find(|row| row.symbol == symbol);
    row.map(|row| row.reason.clone())
}

#[test]
fn a_cross_unit_function_leaves_the_list_only_with_link_standing() {
    let scratch = Scratch::new();
    let (mut units, premise) = pair(&scratch);
    // A matching name alone.
    let unlinked = report(&units, &ExternalLinkPremise::default());
    assert_eq!(
        reason(&unlinked, "helper_ok"),
        Some(StaysUndefined::NoLinkPremise)
    );
    let row = unlinked
        .undefined
        .iter()
        .find(|row| row.symbol == "helper_ok")
        .unwrap();
    assert_eq!(row.same_name_in, ["helper.c"]);
    assert_eq!(row.units, BTreeMap::from([("caller.c".to_owned(), 1)]));
    // A premise without rule 40's facts.
    let mut unread = units.clone();
    unread[1].caller_expectations.clear();
    // A caller built for another target.
    let mut foreign = units.clone();
    foreign[1].link_unit.target = Some("other-target".to_owned());
    // A second unit that defines the function too.
    let mut duplicated = units.clone();
    duplicated.push(extract(&scratch.store(), "second.c", HELPER));
    for (case, wanted) in [
        (&unread, "configuration mismatch"),
        (&foreign, "target mismatch"),
        (&duplicated, "more than one external definition"),
    ] {
        let refused = report(case, &premise);
        let why = reason(&refused, "helper_ok");
        assert!(
            matches!(&why, Some(StaysUndefined::LinkStandingRefused(text)) if text.contains(wanted)),
            "{wanted}: {why:?}"
        );
        assert!(refused.linked.is_empty());
    }
    // The facts extraction reads from Clang are enough.
    let linked = report(&units, &premise);
    assert_eq!(reason(&linked, "helper_ok"), None);
    assert_eq!(linked.linked.len(), 1);
    assert_eq!(linked.linked[0].home, "helper.c");
    // No rule links a global or a field, premise or not.
    for symbol in ["shared", "struct T.a"] {
        assert_eq!(
            reason(&linked, symbol),
            Some(StaysUndefined::NoRuleForThisKind)
        );
    }
    // A home that defines nothing, or defines it weakly.
    let elsewhere = ExternalLinkPremise {
        homes: BTreeMap::from([("helper_ok".to_owned(), "caller.c".to_owned())]),
        ..premise.clone()
    };
    let missing = report(&units, &elsewhere);
    assert_eq!(
        reason(&missing, "helper_ok"),
        Some(StaysUndefined::HomeDoesNotDefine)
    );
    for definition in &mut units[0].unit_symbols.defined {
        definition.binding = Binding::Weak;
    }
    let weak = report(&units, &premise);
    assert_eq!(
        reason(&weak, "helper_ok"),
        Some(StaysUndefined::NotAStrongDefinition)
    );
}

#[test]
fn a_replaceable_or_missing_definition_stays_listed_in_its_own_unit() {
    let source = "static int never(void); int weak(void) __attribute__((weak)); int weak(void) { return 1; }\n\
                  static int own(void) { return 1; }\nint f(void) { return weak() + own() + never(); }";
    let listed = report(&[manifest(source)], &ExternalLinkPremise::default());
    assert_eq!(
        reason(&listed, "weak"),
        Some(StaysUndefined::ReplaceableDefinition)
    );
    assert_eq!(
        reason(&listed, "never"),
        Some(StaysUndefined::NoDefinitionInItsUnit)
    );
    assert_eq!(reason(&listed, "own"), None);
    assert_eq!(listed.undefined.len(), 2);
    assert!(listed.complete.values().all(|complete| *complete));
}

fn record(source: &str, function: &str, report: &LinkAuditReport) {
    let mut rows = vec![format!("cached: {}", report.stats.cached_components)];
    for (name, linked) in &report.functions {
        rows.push(format!("{name}: {:?}", linked.verdict));
    }
    let verdict = format!("{:?}", report.functions[function].verdict);
    verdict_lock::record_running_case(source, &verdict, rows);
}

/// Rewrite every fragment and manifest of `units` into `store` with their
/// symbol tables replaced.
fn retable(
    from: &BinaryFragmentStore,
    to: &BinaryFragmentStore,
    units: &[UnitFragmentManifest],
) -> Vec<UnitFragmentManifest> {
    let mut units = units.to_vec();
    for unit in &mut units {
        unit.unit_symbols = UnitSymbols::unread("stripped");
        for entry in &mut unit.functions {
            let mut fragment = from.read_function(&entry.fragment_id).unwrap();
            fragment.symbols = SymbolTable::unread("stripped");
            entry.symbols = fragment.symbols.clone();
            entry.fragment_id = to.write_function(&fragment).unwrap().0;
        }
        to.write_manifest(unit).unwrap();
    }
    units
}

#[test]
fn no_verdict_or_report_field_depends_on_the_tables() {
    let (with, without) = (Scratch::new(), Scratch::new());
    let (units, premise) = pair(&with);
    let mut units = units;
    let source = "void *make(void); void take(void *p);\nint waits(void) { void *p = make(); take(p); return 0; }";
    units.push(extract_typed(&with.store(), "typed.c", source));
    let stripped = retable(&with.store(), &without.store(), &units);
    assert_ne!(units, stripped);
    let contracts = ResourceContracts::default();
    let full = link_audit(&with.store(), &units, &contracts, &premise).unwrap();
    let bare = link_audit(&without.store(), &stripped, &contracts, &premise).unwrap();
    assert_eq!(full, bare);
    assert_eq!(full.functions["typed.c::waits"].verdict, Verdict::Unknown);
    record(
        &format!("{HELPER}{CALLER}{source}"),
        "caller.c::caller_fn",
        &full,
    );
    // The verdict stage leaves the new field out of its JSON altogether.
    assert!(full.undefined_symbols.is_none());
    let json = serde_json::to_value(&full).unwrap();
    assert!(json.get("undefined_symbols").is_none());
}

#[test]
fn the_tables_are_covered_by_every_digest_and_the_component_cache_key() {
    let scratch = Scratch::new();
    let store = scratch.store();
    let unit = extract(
        &store,
        "unit.c",
        "int ext(int);\nint f(int x) { return ext(x); }\n",
    );
    let contracts = ResourceContracts::default();
    let premise = ExternalLinkPremise::default();
    let run = |unit: &UnitFragmentManifest| {
        let units = std::slice::from_ref(unit);
        let context = LinkContext::default();
        let report = qcore_c_gateway::function_linker::link_audit_with_context(
            &store, units, &contracts, &premise, &context, false,
        );
        report.unwrap().stats.cached_components
    };
    assert_eq!(run(&unit), 0);
    assert_eq!(
        run(&unit),
        1,
        "the same fragment is answered from the cache"
    );

    // One use site's operand, and nothing else, changes.
    let mut changed = unit.clone();
    let id = unit.functions[0].fragment_id.clone();
    let mut fragment = store.read_function(&id).unwrap();
    fragment.symbols.undefined[0].uses[0].operand = Operand::Other;
    let new_id = store.write_function(&fragment).unwrap().0;
    assert_ne!(new_id, id);
    changed.functions[0].fragment_id = new_id.clone();
    assert_eq!(run(&changed), 0, "a changed table is a new component");
    assert_eq!(store.read_function(&new_id).unwrap(), fragment);

    // The manifest's id covers its entries' tables and the unit's symbols.
    let original = store.write_manifest(&unit).unwrap();
    let mut entry_only = unit.clone();
    entry_only.functions[0].symbols = fragment.symbols;
    let mut unit_only = unit.clone();
    unit_only.unit_symbols.unreached += 1;
    for other in [entry_only, unit_only] {
        let id = store.write_manifest(&other).unwrap();
        assert_ne!(id, original);
        assert_eq!(store.read_manifest(&id).unwrap(), other);
    }

    // A byte of a stored table that changes in place is refused.
    let path = store.manifest_path(&original);
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::remove_file(&path).unwrap();
    std::fs::write(&path, bytes).unwrap();
    assert!(
        store
            .read_manifest(&original)
            .unwrap_err()
            .contains("digest")
    );
}

#[test]
fn verdict_lock_matches() {
    let contracts = verdict_lock::canonical_contracts_sha256(&[]);
    let session = verdict_lock::replay_suite(
        "fragment_symbol_table",
        "test",
        "none",
        &contracts,
        &[(
            "no_verdict_or_report_field_depends_on_the_tables",
            no_verdict_or_report_field_depends_on_the_tables as fn(),
        )],
    );
    session.verify_or_emit(include_str!("locks/fragment_symbol_table.verdicts.lock"));
}
