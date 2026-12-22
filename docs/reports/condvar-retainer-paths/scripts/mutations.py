"""Remove each part of the fix in turn and run the condvar controls (from the worktree root).
With arguments, only the mutations whose name contains one of them."""
import subprocess
import sys

ENV = "/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh"
G = "crates/qcore-c-gateway/src/condvar_census.rs"
C = "crates/qcore-c-gateway/src/condvar_census/confined.rs"
A = "crates/quirin-source-analysis/src/condvar_join_census.rs"
K = "crates/qcore-core/src/condvar_join.rs"
MUTATIONS = [
    ("the old rule: only a thread of a listed file counts", A,
     "if !whole && families.cannot_use(thread) {",
     'if !whole && !release.file.starts_with("tests/runtime/in_tail.c") {'),
    ("no thread is excluded (a blanket refusal)", K, "        Some(_) => Ok(()),\n",
     '        Some(_) => Err("never".to_owned()),\n'),
    ("a named foreign object is ignored", K, "        }) => Err(why.clone()),", "        }) if why.is_empty() => Err(why.clone()),"),
    ("an unread callee is ignored", C, "if self.macros.contains(&name) || found.is_none() {",
     "if self.macros.contains(&name) {"),
    ("the argument may be used", C, "if !discarded {", "if false && !discarded {"),
    ("a macro is not seen", C, "_ if self.macros.contains(text) => {", "_ if false && self.macros.contains(text) => {"),
    ("a directive in the body is not seen", C, "            .any(|line| span.contains(line))", "            .any(|line| false && span.contains(line))"),
    ("a scope does not end", C, "                    scopes.pop();\n", ""),
    ("a hidden entry name is accepted", C, "if exact.is_none() && doubt.is_none() {", "if false && doubt.is_none() {"),
    ("only the first definition of a name is read", C, "for id in found.into_iter().flatten() {",
     "for id in found.into_iter().flatten().take(1) {"),
    ("a whole-engine release leaves a confined thread out", A,
     "if !whole && families.cannot_use(thread) {", "if families.cannot_use(thread) {"),
    ("an underived spawner is ignored", A, "if let Some((spawner, entry)) = missing {",
     "if let Some((spawner, entry)) = missing.filter(|_| false) {"),
    ("a root without a reading is ignored", A, "        if reaching.contains(root)\n",
     "        if false && reaching.contains(root)\n"),
    ("another thread's call of the destroy is ignored", A,
     "if !test_threads.contains(context.thread.as_str()) {", "if false && !test_threads.contains(context.thread.as_str()) {"),
    ("an underived path to the destroy is ignored", A, "if let Some(why) = derived[target].unresolved.iter().next() {",
     "if let Some(why) = derived[target].unresolved.iter().next().filter(|_| false) {"),
    ("an unkeyed signal is ignored", G, "if let Some(site) = unkeyed {", "if let Some(site) = unkeyed.filter(|_| false) {"),
    ("a loop that changes the threads is read as one iteration", G,
     "let repeats = self.repeats_a_thread_change(definition, stmt);", "let repeats: Option<String> = None;"),
    ("a call that starts a thread in the loop is not followed", G,
     ".is_some_and(|callee| self.threading.contains(&callee))", ".is_some_and(|callee| false && self.threading.contains(&callee))"),
    ("`do … while (0)` counts as a loop", G, 'if cond.is_some_and(|range| texts(tokens, range) == ["0"]) {', "if false {"),
    ("the condition does not run again", G, "if repeats.is_some()\n", "if false && repeats.is_some()\n"),
]
for name, path, old, new in MUTATIONS:
    if len(sys.argv) > 1 and not any(part in name for part in sys.argv[1:]):
        continue
    with open(path, encoding="utf-8") as handle:
        source = handle.read()
    assert source.count(old) == 1, (name, source.count(old))
    try:
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(source.replace(old, new))
        run = subprocess.run(
            ["sh", ENV, "python3", "scripts/gate_slot.py", "build", "--", "cargo", "test", "--no-fail-fast",
             "-p", "quirin-source-analysis", "--test", "condvar*"], capture_output=True, text=True, check=False)
        lines = (run.stdout + run.stderr).splitlines()
        failed = sorted({line.split()[1] for line in lines if line.startswith("test ") and line.endswith("FAILED")})
        errors = [line for line in lines if line.startswith("error[")]
        print("CAUGHT" if failed else "MISSED", "-", name, "-", failed, errors[:2], flush=True)
    finally:
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(source)
