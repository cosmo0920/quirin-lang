"""Remove each part of the fix in turn and run the condvar controls (from the worktree root).
With arguments, only the mutations whose name contains one of them."""
import subprocess
import sys

ENV = "/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh"
G = "crates/qcore-c-gateway/src/condvar_census.rs"
U = "crates/qcore-c-gateway/src/condvar_census/unseen.rs"
A = "crates/quirin-source-analysis/src/condvar_join_census.rs"
MUTATIONS = [
    ("start: no expression opens the path", G,
     "global.open_for(self.unseen.start_in(definition, range).as_ref());", ""),
    ("start: a body the reader does not enter is ignored", G,
     "global.open_for(unentered.as_ref());", ""),
    ("start: a field call is ignored", U, 'if matches!(before, "." | "->") {', 'if false && matches!(before, "." | "->") {'),
    ("start: a call by a value's name is ignored", U, "if self.values[definition].contains(text) {",
     "if false && self.values[definition].contains(text) {"),
    ("start: a call through an expression is ignored", U,
     'if before == "]" || (before == ")" && !is_cast(tokens, start, index)) {', "if false {"),
    ("start: a cast is a call", U, "!is_cast(tokens, start, index)", "true"),
    ("start: an unread call is ignored", U,
     "[] => return may(index, format!(\"the call of `{text}`, which is not read,\")),", "[] => {}"),
    ("start: no function has a role", U, "[] if self.has_role(text) => {}", "[] if false && self.has_role(text) => {}"),
    ("start: a macro is ignored", U, "if !inert {", "if false && !inert {"),
    ("start: every macro counts", U, "if !inert {", "if true || !inert {"),
    ("start: an include in a root is ignored", G, "global.open_for(self.unseen.included_code(root).as_ref());", ""),
    ("start: an include in a callee is ignored", G,
     "global.open_for(self.unseen.included_code(definition).as_ref());", ""),
    ("start: two bodies are read as the first", U, "if several.iter().any(|id| self.threading.contains(id)) {", "if false {"),
    ("start: a loop does not repeat an unseen start", G,
     '.or_else(|| unseen.map(|why| format!("in a loop, {why}")))', ".or_else(|| unseen.filter(|_| false))"),
    ("start: a joined thread's unseen start is ignored", A,
     "if let Some(why) = self.reading.unseen_descendants.get(parent)",
     "if let Some(why) = self.reading.unseen_descendants.get(parent).filter(|_| false)"),
    ("start: the last signal ignores an unseen start", A,
     ".map_or(Phase::AfterLastSignal, Phase::Unknown)", ".map_or(Phase::AfterLastSignal, |_| Phase::AfterLastSignal)"),
    ("value: no write is forgotten", G,
     "        for name in unseen::written(tokens, range) {\n            env.remove(&name);\n        }\n", ""),
    ("value: a loop's head keeps every value", G, "if !written.is_empty() {", "if false && !written.is_empty() {"),
    ("value: `do` tests before its body", G, "let body_first = *plain && cond.is_some();", "let body_first = false;"),
    ("value: a call's value is the expression's", G, "let value = value.filter(|_| is_one_call);", ""),
    ("value: an untracked name gets a value", G, "match assigned_value.filter(|_| is_tracked(name)) {", "match assigned_value {"),
    ("value: a name declared twice is one object", U, "*count == 1\n", "*count >= 1\n"),
    ("value: an address taken elsewhere is ignored", U, "&& !taken.contains(name)\n", "\n"),
    ("value: nothing is remembered (a blanket refusal)", G, "match assigned_value.filter(|_| is_tracked(name)) {",
     "match assigned_value.filter(|_| false) {"),
    ("name: a shared entry is spawned as one thread", G,
     "                        global\n                            .unresolved\n"
     "                            .extend(self.shared_entries.get(&entry).cloned());\n", ""),
    ("name: no entry name is shared", U, "functions.len() + usize::from(*other) > 1)", "functions.len() + usize::from(*other) > 9)"),
    ("name: every entry name is shared (a blanket refusal)", U, "functions.len() + usize::from(*other) > 1)",
     "functions.len() + usize::from(*other) > 0)"),
]
missed = 0
for name, path, old, new in MUTATIONS:
    if len(sys.argv) > 1 and not any(part in name for part in sys.argv[1:]):
        continue
    with open(path, encoding="utf-8") as handle:
        source = handle.read()
    assert source.count(old) == 1, (name, source.count(old))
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
