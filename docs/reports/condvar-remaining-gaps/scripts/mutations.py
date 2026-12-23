"""Remove each part of the fix in turn and run the condvar controls (from the worktree root).
With arguments, only the mutations whose name contains all of them; `--check` only finds the texts."""
import subprocess
import sys

ENV = "/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh"
S = "crates/qcore-c-gateway/src/condvar_census"
G, E, V, L, U = f"{S}.rs", f"{S}/evaluated.rs", f"{S}/values.rs", f"{S}/last_use.rs", f"{S}/unseen.rs"
A = "crates/quirin-source-analysis/src/condvar_join_census.rs"
K = "crates/qcore-core/src/condvar_join.rs"
MUTATIONS = [
    ("call: every call is made", E, "skipped.insert(index);", ""),
    ("call: every call may be skipped (a blanket refusal)", E, "&& levels.iter().any(|level| level.whole || level.rest)", ""),
    ("call: only the innermost level counts", E, "levels.iter().any(", "levels.iter().rev().take(1).any("),
    ("call: `?` is no guard", E, '"&&" | "||" | "?" | "and" | "or"', '"&&" | "||" | "and" | "or"'),
    ("call: `and` is no guard", E, '"&&" | "||" | "?" | "and" | "or"', '"&&" | "||" | "?"'),
    ("call: a comma ends an open arm", E, '"," if levels[last].open_arms == 0 =>', '"," =>'),
    ("call: a comma ends nothing", E, "levels[last].rest = false,", "{}"),
    ("call: an unevaluated operand is evaluated", E, "|| UNEVALUATED.contains(&text)", ""),
    ("call: a macro makes its argument", E, "whole: macro_call || statement_expression,", "whole: statement_expression,"),
    ("call: a macro hides no guard", E, "macros.get(text).is_some_and(|reading| reading.guards)", "false"),
    ("call: a macro named like a role has it", U, "if !reading.inert || self.has_role(text) {", "if !reading.inert {"),
    ("call: a macro named `exit` exits", G, "&& !self.unseen.macros.contains_key(&name)\n", "\n"),
    ("call: a lock that may not be taken is held", G, "if sure {\n                            state.must.insert(key.clone());\n                        }",
     "state.must.insert(key.clone());"),
    ("value: every type holds every value", V, "Val::Const(value) => (self.least..=self.most).contains(value),", "Val::Const(_) => true,"),
    ("value: every type keeps an error number", V, "Val::NonZero => self.nonzero,", "Val::NonZero => true,"),
    ("value: a call returns what its body does", G, "value.and_then(|value| holds.keep(value))", "value"),
    ("value: `010` is ten", V, "[b'0', _, ..] => (&text[1..], 8),", "[b'0', _, ..] => (text, 10),"),
    ("value: a literal has any width", V, "i32::from_str_radix(digits, base).ok().map(i64::from)", "i64::from_str_radix(digits, base).ok()"),
    ("value: `!i == 1` is `!(i == 1)`", G, "!bare_not || *value == 0", "true"),
    ("value: an unknown type is an int", V, "return Self::range(0, 1);", "return Self::range(i64::from(i32::MIN), i64::from(i32::MAX));"),
    ("value: a declarator takes no type of its own", U, 'pointer = at(declarator) == "*";', ""),
    ("last: the kernel ignores the other uses", K, "match evidence.other_uses.first() {", "match None::<&String> {"),
    ("last: every last use is refused (a blanket refusal)", K, "    evidence.one_thread.clone()?;\n", '    return Err("x".to_owned());\n    #[allow(unreachable_code)]\n    evidence.one_thread.clone()?;\n'),
    ("last: any number of starts", G, "last_use.started_once(definition)?;", ""),
    ("last: a loop starts once", L, "2 * inner", "inner"),
    ("last: a second start is not added", L, "count += if", "count = if"),
    ("last: the signaller is no entry", G, 'return Err(format!("`{signaller}` is also a thread\'s entry"));', ""),
    ("last: the predicate is anybody's", G, "last_use.predicate_follows_the_signal((fact, body), *section)?;", ""),
    ("last: a store in the signaller is in its section", L, "&& section.0 < index && index < section.1", ""),
    ("last: an address is no store", L, 'return Some("reached by its address");', "return None;"),
    ("last: a whole object keeps the predicate", L, 'return refuse(definition.file, index, "written with its whole object");', ""),
    ("last: every store counts (a blanket refusal)", L, "(!waiting).then_some", "(waiting || true).then_some"),
    ("last: observed under any mutex", A, ".contains(&(fact.clone(), mutex.clone()))\n                                    })",
     ".iter().any(|(found, _)| found == fact)\n                                    })"),
    ("last: an unkeyed wait is of another condvar", A, "object.as_deref().is_some_and(|object| object != condvar)", "object.as_deref() != Some(condvar)"),
    ("last: an init is no use", A, "ReadSite::Lifecycle(phase) if !phase.fresh =>", "ReadSite::Lifecycle(phase) if false && !phase.fresh =>"),
    ("last: a read is final beside an unseen thread", A, "return Some((condvar, ReadLicence::Unknown(why)));", "let _ = why;"),
    ("last: only a plain argument publishes", G, "state.fresh.remove(&tokens[index].text);", "if index == open + 2 { state.fresh.remove(&tokens[index].text); }"),
]
missed = 0
for name, path, old, new in MUTATIONS:
    if any(part not in name for part in sys.argv[1:] if part != "--check"):
        continue
    with open(path, encoding="utf-8") as handle:
        source = handle.read()
    assert source.count(old) == 1, (name, source.count(old))
    if "--check" in sys.argv:
        continue
    try:
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(source.replace(old, new))
        run = subprocess.run(["sh", ENV, "python3", "scripts/gate_slot.py", "build", "--", "cargo", "test", "--no-fail-fast",
                              "--target-dir", "private/target", "-p", "quirin-source-analysis", "--test", "condvar*"],
                             capture_output=True, text=True, check=False)
        lines = (run.stdout + run.stderr).splitlines()
        failed = sorted({line.split()[1] for line in lines if line.startswith("test ") and line.endswith("FAILED")})
        errors = [line for line in lines if line.startswith("error[")]
        missed += not failed
        print("CAUGHT" if failed else "MISSED", "-", name, "-", failed, errors[:2], flush=True)
    finally:
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(source)
sys.exit(1 if missed else 0)
