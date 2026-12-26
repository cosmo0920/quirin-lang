#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Mutate each check of the symbol tables; a named test must fail.

Usage: mutations.py LOG_DIR [NAME...]  (from the repository root, under the toolchain)
Each mutation rewrites bytes in place and restores them; a green run ends it.
"""
import pathlib
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
READER, TABLE, LINK, FRAGMENT = (
    SRC / name
    for name in (
        "fragment_symbol_reader.rs",
        "fragment_symbols.rs",
        "fragment_symbol_link.rs",
        "function_fragment.rs",
    )
)
MUTATIONS = [
    ("cleanup-call-dropped", READER, 'self.site(RawSymbol::Function(function.to_owned()), begin(node), call);', "let _ = call;"),
    ("store-hides-read", READER, "if store { &mut stores } else { &mut uses }", "if store || stores.contains_key(&symbol) { &mut stores } else { &mut uses }"),
    ("compound-assignment-is-a-store", READER, 'let target = context.with(Access::ReadWrite, Operand::AssignTarget);', 'let target = context.with(Access::Write, Operand::AssignTarget);'),
    ("partial-store-defines-the-field", READER, "matches!(site.operand, Operand::AssignTarget | Operand::Initializer)", "site.operand != Operand::Other"),
    ("computed-call-unmarked", READER, 'self.mark(context, OpenCause::ComputedCall, &detail, begin(target));\n                self.visit(', 'self.visit('),
    ("call-through-local-unmarked", READER, 'self.mark(context, OpenCause::ComputedCall, &detail, begin(target));\n                }', "let _ = detail;\n                }"),
    ("union-unmarked", READER, "if record.union {\n                return true;", "if record.union {\n                return false;"),
    ("cast-unmarked", READER, "if self.is_typed_pointer(&from) || self.is_typed_pointer(&to) {", "if false {"),
    ("erased-record-unmarked", READER, "if self.is_typed_pointer(&from) || self.is_typed_pointer(&to) {", "if self.is_typed_pointer(&to) {"),
    ("dereference-unmarked", READER, "if !member && context.access != Access::Address && !self.is_record(&ty) {", "if false {"),
    ("record-copy-unmarked", READER, 'if self.is_record(&to) {', "if false {"),
    ("zero-initialiser-unmarked", READER, 'let detail = format!("members of {ty} set to zero");\n                self.mark(context, OpenCause::WholeRecord, &detail, begin(node));', ""),
    ("offsetof-unmarked", READER, "self.mark(context, OpenCause::OffsetOf, &spelled, begin(node));", "let _ = spelled;"),
    ("assembly-unmarked", READER, "self.mark(context, OpenCause::InlineAssembly, detail, begin(node));", "let _ = detail;"),
    ("file-assembly-unmarked", READER, '            "FileScopeAsmDecl" => {', '            "FileScopeAsmDecl" if node.is_null() => {'),
    ("array-bound-unmarked", READER, "self.body.mark(OpenCause::VariableArrayBound, ty, at);", "let _ = at;"),
    ("parameter-bound-unmarked", READER, "self.array_bound(&spelled, begin(parameter));", "let _ = spelled;"),
    ("attribute-unmarked", READER, "other => self.mark(context, OpenCause::Attribute, other, begin(node)),", "_ => {}"),
    ("alias-unmarked", READER, "self.unit.mark(OpenCause::Attribute, &detail, begin(node));", "let _ = detail;"),
    ("unread-member-unmarked", READER, 'let detail = format!("member {name} of a record that was not read");\n            self.mark(context, OpenCause::UnsupportedNode, &detail, at);', ""),
    ("unnamed-record-unmarked", READER, "&& self.record_name(&self.fields[id].record).is_none()", "&& false && id.is_empty()"),
    ("directive-unmarked", READER, "if let Some(offset) = directive(unit.source) {", "if let Some(offset) = directive(unit.source).filter(|_| false) {"),
    ("directive-unit-only", READER, "table.open.extend(everywhere.iter().cloned());", ""),
    ("static-first-declaration-ignored", READER, 'declared.internal |= storage == "static";', 'declared.internal = storage == "static";'),
    ("weak-ignored", READER, '"WeakAttr" => declared.weak = true,', '"WeakAttr" => {}'),
    ("tentative-is-external", READER, "Binding::ExternalOrCommon\n", "Binding::External\n"),
    ("inline-is-external", READER, "Binding::InlineOnly\n", "Binding::External\n"),
    ("typedef-slot-missed", READER, ".is_some_and(|inner| is_function_type(self.resolved(inner)))", ".is_some_and(|_| false)"),
    ("unevaluated-listed", READER, 'node["nonOdrUseReason"] == "unevaluated"', "node.is_null()"),
    ("unselected-association-listed", READER, "} else if selects(child) || !known {", "} else {"),
    ("inline-header-body-dropped", READER, ".filter(|(name, _)| reached.contains(name) && !extracted.contains(name))", ".filter(|(name, _)| name.is_empty())"),
    ("fallback-table-complete", TABLE, "obligations: Vec::new(),\n            open: unread_mark(why),", "obligations: Vec::new(),\n            open: { let _ = why; Vec::new() },"),
    ("unread-default-complete", TABLE, "    vec![OpenMark {\n        cause: OpenCause::UnitUnread,", "    if !reason.contains(\"undeclared_type\") { return Vec::new(); }\n    vec![OpenMark {\n        cause: OpenCause::UnitUnread,"),
    ("obligation-of-shared-name", TABLE, "if candidates.len() != 1 || (!place && locals.contains(name)) {", "if candidates.is_empty() || (!place && locals.contains(name)) {"),
    ("obligation-of-local-name", TABLE, "if candidates.len() != 1 || (!place && locals.contains(name)) {", "if candidates.len() != 1 {"),
    ("obligation-of-any-site", TABLE, "} else if all == 1 {", "} else if all >= 1 {"),
    ("observation-ignored", TABLE, "if !audit.has_observations {", "if true {"),
    ("nothing-waits-in-unknown", TABLE, "if audit.verdict == Verdict::Safe {", "if audit.verdict != Verdict::Unsafe {"),
    ("name-match-links", LINK, "None => Ok(home),\n        Some(reason) => Err(StaysUndefined::LinkStandingRefused(reason)),", "_ => Ok(home),"),
    ("weak-home-links", LINK, "Some(_) => return Err(StaysUndefined::NotAStrongDefinition),", "Some(_) => {}"),
    ("weak-own-definition-final", LINK, "Binding::Weak | Binding::Common | Binding::ExternalOrCommon => {\n                            StaysUndefined::ReplaceableDefinition\n                        }", "Binding::Weak | Binding::Common | Binding::ExternalOrCommon => continue,"),
    ("open-unit-not-counted", LINK, "*complete &= !cause.affects(*kind);", "*complete &= *complete || cause.affects(*kind);"),
    ("fragment-table-not-stored", FRAGMENT, "            symbols: wire.symbols,\n", "            symbols: { let _ = wire.symbols; SymbolTable::default() },\n"),
]

def run(log):
    unit = subprocess.run(
        ["cargo", "test", "-p", "qcore-c-gateway", "--lib", "fragment_symbols"],
        capture_output=True, text=True,
    )
    suite = subprocess.run(
        ["cargo", "test", "-p", "qcore-c-gateway", "--test", "fragment_symbol_table"],
        capture_output=True, text=True,
    )
    text = unit.stdout + unit.stderr + suite.stdout + suite.stderr
    log.write_text(text)
    failed = sorted({
        line.split()[1]
        for line in text.splitlines()
        if line.startswith("test ") and line.endswith("FAILED")
    })
    compiled = "could not compile" not in text
    return compiled, unit.returncode == 0 and suite.returncode == 0, failed


def main():
    logs = pathlib.Path(sys.argv[1])
    logs.mkdir(parents=True, exist_ok=True)
    survivors = 0
    chosen = [m for m in MUTATIONS if not sys.argv[2:] or m[0] in sys.argv[2:]]
    for name, path, old, new in chosen:
        original = path.read_bytes()
        source = original.decode()
        if source.count(old) != 1:
            print(f"{name}: INVALID, {source.count(old)} matches")
            survivors += 1
            continue
        path.write_bytes(source.replace(old, new).encode())
        try:
            compiled, green, failed = run(logs / f"{name}.log")
        finally:
            path.write_bytes(original)
            assert path.read_bytes() == original
        caught = compiled and not green and failed
        survivors += not caught
        state = "caught" if caught else ("DOES NOT COMPILE" if not compiled else "SURVIVED")
        print(f"{name}: {state} by {', '.join(failed) or '-'}", flush=True)
    compiled, green, _ = run(logs / "baseline.log")
    print(f"baseline after the last mutation: {'green' if compiled and green else 'RED'}")
    print(f"{len(chosen)} mutations, {survivors} not caught")
    return 1 if survivors or not green else 0


if __name__ == "__main__":
    sys.exit(main())
