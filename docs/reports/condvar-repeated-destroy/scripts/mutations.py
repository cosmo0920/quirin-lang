"""Remove each part of the fix in turn and run the condvar controls (from the worktree root).
With arguments, only the mutations whose name contains all of them; `--check` only finds the texts."""
import subprocess
import sys

ENV = "/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh"
D = "crates/qcore-c-gateway/src/condvar_census/destroyed.rs"
G = "crates/qcore-c-gateway/src/condvar_census.rs"
A = "crates/quirin-source-analysis/src/condvar_join_census.rs"
K = "crates/qcore-core/src/condvar_join.rs"
MUTATIONS = [
    ("kernel: an earlier destroy is ignored (the base's decision)", K, "match earlier {", "match None::<&str>.filter(|_| earlier.is_some()) {"),
    ("census: the verdict is not joined", A, "verdict: verdict.join(existence_verdict(site.destroyed_before.as_deref())),", "verdict: { let _ = existence_verdict(None); verdict },"),
    ("loop: a body is read once", D, "Some(next) if next != entry => entry = next,", "Some(next) if false && next != entry => entry = next,"),
    ("loop: `do … while (0)` repeats", D, "back.filter(|_| !once)", "back"),
    ("loop: the step is not read", D, "back = back.and_then(|state| self.expression(definition, *step, state));", "let _ = step;"),
    ("loop: a `break` leaves with nothing", D, "let exit = join(frame, exit, flow.breaks);", ""),
    ("path: an arm's destroys are dropped", D, "        for (key, site) in &other.destroyed {\n            note(&mut self.destroyed, key.clone(), site);\n        }\n", ""),
    ("path: an init on one arm is one on both", D, "self.destroyer(frame, &object, Some(name)).is_none()\n                    && other", "true || self.destroyer(frame, &object, Some(name)).is_none()\n                    && other"),
    ("path: `exit` returns", D, "live &= !(sure && self.tables.exits.contains(&text));", ""),
    ("name: a destroy keeps what is made", D, "!object.may_be(&Object::Key(key.clone())) || apart(frame, base.as_deref(), Some(name))", "true"),
    ("name: two declared objects are one", D, "if a != b && frame.objects.contains_key(a) && frame.objects.contains_key(b)", "if false && a != b && frame.objects.contains_key(b)"),
    ("name: any two names are two objects", D, "if a != b && frame.objects.contains_key(a) && frame.objects.contains_key(b)", "if a != b"),
    ("name: a pointer that changes keeps its object", D, "state.rename(name);", ""),
    ("name: a pointer that changes keeps its destroys", D, "self.destroyed.retain(|key, _| !of_name(key));", "let moved: Vec<(Object, String)> = Vec::new();"),
    ("name: a new allocation is not made", D, "None => fresh && state.running(&object).is_none(),", "None => false,"),
    ("init: one that may not run counts", D, "let sure = !skipped.contains(&call.name)\n                &&", "let sure ="),
    ("init: one in no fixed order counts", D, "                && !loose.contains(&call.name)\n", ""),
    ("init: a macro of its name counts", D, "                && !self.unseen.macros.contains_key(text);", ";"),
    ("init: none counts (a blanket refusal)", D, "state.made.extend(made);\n            live", "live"),
    ("order: C orders every call", D, "&& !ordered(tokens, range.0, first.close, second.name)", "&& false"),
    ("order: a comma orders nothing", D, "found |= !separates;", "let _ = separates;"),
    ("order: a macro runs its argument once", D, "self.may_repeat(tokens, range, call.name)\n                    ||", ""),
    ("call: a callee is not entered with the caller's destroys", D, "        for ((object, _), site) in &state.destroyed {\n            note(&mut inner.destroyed, (object.clone(), None), site);\n        }\n", ""),
    ("call: a callee's destroys are not the caller's", D, "                if call.spawned.is_none() {\n                    state.destroy(frame, object, base, &site);", "                if call.spawned.is_none() {\n                    let _ = base;"),
    ("call: a callee leaves nothing destroyed", D, "                note(&mut left, (object.clone(), place), site);".lstrip(), "let _ = (place, site, object);"),
    ("call: a callee's `init` ends no destroy of its own", D, "state.destroyed.remove(&destroyed);", "let _ = destroyed;"),
    ("call: an init ends a destroy of the pointer's old object", D, "if !renamed.contains(name.as_str()) {", "if true {"),
    ("call: an init ends every destroy", D, "state.destroyed.remove(&destroyed);", "let _ = destroyed; state.destroyed.clear();"),
    ("call: what a callee makes is not made", D, "for (position, key) in self.makes.get(&callee).into_iter().flatten() {", "for (position, key) in self.makes.get(&callee).into_iter().flatten().take(0) {"),
    ("call: an argument's object is not handed down", D, "inner.made.insert((parameter.clone(), key.clone()));", ""),
    ("call: an unread call destroys nothing it is given", D, "if self.followed || !call.callees.is_empty() || self.unseen.has_role(text) {", "if true {"),
    ("call: an unread call destroys nothing else", D, "        state.hid = true;\n        let frame", "        return;\n        #[allow(unreachable_code)]\n        let frame"),
    ("call: a macro's destroy is not seen", D, "if self.unseen.replacements.contains(destroy) {", "if false && self.unseen.replacements.contains(destroy) {"),
    ("call: included code destroys nothing", D, "        let site = self.at(definition, body);\n", "        let site = self.at(definition, body);\n        if true {\n            return None;\n        }\n"),
    ("call: a body that only includes code is not read", D, "if unseen.included_code(id).is_some() {", "if false {"),
    ("thread: a started destroy is ordered", D, "                    state.destroy_elsewhere(object, &site);", "                    state.destroy(frame, object, base, &site);"),
    ("thread: an init ends a running thread's destroy", D, "made.retain(|(_, key)| state.running(&Object::Key(key.clone())).is_none());", ""),
    ("thread: a starter's threads are not the caller's", D, "            for (object, site) in &effects.elsewhere {\n                state.destroy_elsewhere(object.clone(), site);\n            }\n", ""),
    ("start: an open function starts clean", D, "} else if open.contains(id) {\n                self.after(every.iter().copied())", "} else if open.contains(id) {\n                State::default()"),
    ("start: an uncalled function starts clean", D, "self.after(starts.iter().copied().filter(|other| other != id))", "State::default()"),
    ("start: a test root starts with every destroy", D, "if followed || (roots.contains(id) && !open.contains(id)) {", "if followed {"),
    ("use: a wait or signal is no use", D, "if destroy != followed {", "if destroy && !followed {"),
    ("use: a wait counts a thread's destroys", D, "elsewhere.into_iter().filter(|_| !self.followed)", "elsewhere"),
    ("use: a wait counts what a thread it sees started may destroy", D, "} else if !self.followed {", "} else {"),
    ("use: a wait counts what is not followed", D, "if destroy != followed {", "if !followed {"),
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
