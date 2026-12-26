"""Remove each part of the fix in turn and run the condvar controls (from the worktree root).
With arguments, only the mutations whose name contains all of them; `--check` only finds the texts."""
import subprocess
import sys

ENV = "/home/cosmo/Documents/GitHub/quirin-lang/private/toolchain/env.sh"
I = "crates/qcore-c-gateway/src/condvar_census/initialised.rs"
A = "crates/quirin-source-analysis/src/condvar_join_census.rs"
K = "crates/qcore-core/src/condvar_join.rs"
MUTATIONS = [
    ("kernel: a raw object is ignored (the base's decision)", K, "match raw {", "match None::<&str>.filter(|_| raw.is_some()) {"),
    ("census: the verdict is not joined", A, ".join(initialisation_verdict(site.uninitialised.as_deref()))", ".join(initialisation_verdict(None))"),
    ("object: a declared one is ready", I, "if made && variable.single {", "if true {"),
    ("object: a declared one is new once, not at each run", I, "if variable.automatic && range.0 <= variable.at", "if false && range.0 <= variable.at"),
    ("object: a parameter of a struct type is no object", I, "                // A copy of a condvar is none.\n", "                Some(tag) if !tag.is_empty() => {}\n"),
    ("object: an allocated one is ready", I, "Some(at(\"the object allocated\", name))", "None"),
    ("object: one an unread call returns is ready", I, "(!finds).then(|| at(\"the object got from the call, which is not read,\", name))", "(false && !finds).then(|| at(\"the object got from the call, which is not read,\", name))"),
    ("object: `container_of` makes one", I, "(!finds).then(||", "(finds || !finds).then(||"),
    ("object: one an unread call leaves in a pointer is ready", I, "&& let [\"&\", name] = texts(tokens, bare).as_slice()\n                    && names.variable(name).is_none()", "&& let [\"&\", name] = texts(tokens, bare).as_slice()\n                    && false && names.variable(name).is_none()"),
    ("object: one a call through a pointer returns is ready", I, "return at(\"the object got from the call through a pointer\", open);", "let _ = open;"),
    ("object: one an address leads to is ready", I, "return known(\"the object whose address is taken\", range.0);", "return Origin::Found;"),
    ("object: the one after it is this one", I, "return known(\"the object a step leads to\", range.0);", "return Origin::Found;"),
    ("object: `p++` keeps the object", I, "origin.as_ref().unwrap_or(&stepped),", "origin.as_ref().unwrap_or({ let _ = &stepped; &Origin::Found }),"),
    ("object: a compound literal is ready", I, "return known(\"the object made\", range.0);", "return Origin::Found;"),
    ("object: a copy over one keeps the condvar", I, "if through || (names.variable(name).is_some() && !declares) {", "if through || (false && !declares) {"),
    ("object: a pointer copy over one keeps the condvar", I, "if through || (names", "if (names"),
    ("object: `memset` over one keeps the condvar", I, "&& tables.overwriters.contains(&text)", "&& false"),
    ("object: `memset` over the condvar alone keeps it", I, ".or_else(|| Some(names.condvar(tokens, *range)?.0.0))", ""),
    ("object: what a caller that is not read hands over is ready", I, "            handed(&reader, id)\n        };", "            State::default()\n        };"),
    ("object: a pointer to a condvar is followed", I, ".or_insert_with(|| format!(\"what `{words}` points at, which is not followed\"));\n            return;", ".or_insert_with(|| format!(\"what `{words}` points at, which is not followed\"));\n            self.reached.remove(&(id, call.name));\n            return;"),
    ("object: a freed one is still there", I, "state.end(&name);", "let _ = &name;"),
    ("static: a file's initialised object is raw", I, "return Origin::Ready(keys);", "let _ = keys;"),
    ("static: a file's raw object is found by nobody", I, "if !array && !found {", "if true || !array && !found {"),
    ("static: no initialiser counts", I, "if made && variable.single {", "if false && made && variable.single {"),
    ("static: the initialiser of any field counts", I, "[\".\", field, \"=\", value] if *value == initialiser => {", "[\".\", field, \"=\", value] if *value == initialiser || *field == \"done\" => {\n                    ready.insert(\"cond\".to_owned());"),
    ("static: an earlier initialiser of the field counts", I, "ready.retain(|field| !other.contains(field));", "let _ = &other;"),
    ("static: a value after a designator is placed", I, "[first, ..] if *first != \".\" => return BTreeSet::new(),", "[first, ..] if *first != \".\" => { ready.insert(\"cond\".to_owned()); }"),
    ("static: a position is not counted", I, "if value.as_slice() == [initialiser] {", "if values.iter().any(|value| value.as_slice() == [initialiser]) {"),
    ("static: a macro is one value", I, "words.iter().all(|word| !unseen.macros.contains_key(*word)) && !words.is_empty()", "!words.is_empty()"),
    ("static: a macro of the token's name counts", I, "initialiser.filter(|token| !unseen.macros.contains_key(*token))", "initialiser"),
    ("static: a struct with two definitions has the last one's order", I, "if known.as_ref().is_some_and(|known| *known != fields) {", "if false {"),
    ("path: an init on one arm is one on both", I, "self.ready.retain(|place| other.ready.contains(place));", "self.ready.extend(other.ready.iter().cloned());"),
    ("path: a raw object on one arm is on neither", I, "                None => {\n                    self.raw.insert(id.clone(), theirs.clone());\n                }", "                None => {}"),
    ("path: a name of one arm is lost", I, "own.escaped |= theirs.escaped || own.names != theirs.names;", "own.escaped |= theirs.escaped;"),
    ("path: `exit` returns", I, "live &= !(sure && tables.exits.contains(&text));", ""),
    ("path: `do … while (0)` repeats", I, "back.filter(|_| !once)", "back"),
    ("path: `for (;;)` leaves nothing for other threads", I, "state.clone().filter(|_| self.summarising)", "state.clone().filter(|_| false)"),
    ("path: a write under a guard is made", I, "let before = guarded.then(|| state.clone());", "let before = guarded.then(|| state.clone()).filter(|_| false);"),
    ("path: a null pointer names an object", I, "if null {\n                    state.end(name);", "if false && null {\n                    state.end(name);"),
    ("init: one that may not run counts", I, "let sure = !skipped.contains(&call.name)\n                &&", "let sure ="),
    ("init: a macro of its name counts", I, "                if init && !unseen.macros.contains_key(text) {", "                if init {"),
    ("init: a failed one counts, by its result", I, "state.settle(name, |value| admits(value, test, taken));", ""),
    ("init: a failed one counts, by its call", I, "state.settle(&format!(\"@{first}\"), |value| admits(value, test, taken));", ""),
    ("init: a result changed since is the init's", I, "        state.results.remove(name);\n", ""),
    ("init: none counts (a blanket refusal)", I, "        self.ready.insert(place.clone());\n        for raw", "        for raw"),
    ("init: one of any name is this one's", I, "let ends = raw.names.contains(name) && id.0", "let ends = id.0"),
    ("name: a pointer that changes keeps its condvar", I, "        self.ready.retain(|(of, _)| of != name);\n        for outcome", "        for outcome"),
    ("name: an address that is stored is not", I, "            state.escape(text(index));", ""),
    ("name: another pointer cannot name a stored one", I, "|| raw.escaped && !(itself && raw.variable.is_some())", ""),
    ("name: a second name is no name of it", I, "raw.names.insert(name.to_owned());\n                        state.raw.extend(split(id, raw));\n                    }\n                }\n                state.ready", "raw.escaped = false;\n                        state.raw.extend(split(id, raw));\n                    }\n                }\n                state.ready"),
    ("name: a `void *` holds nothing", I, "None if names.frame.untyped.contains(name) => vec![Held::Any],", ""),
    ("call: an argument is ready", I, "inner.raw.insert((held.clone(), site.clone(), *at), handed);", "let _ = handed;"),
    ("call: a ready argument is not", I, "                    inner\n                        .ready\n                        .extend(ready.map(|(_, key)| (parameter.clone(), key.clone())));", "                    let _ = ready;"),
    ("call: a callee initialises nothing", I, "Some((names.pointed(tokens, *range)?, key.clone()))", "Some((names.pointed(tokens, *range)?, key.clone())).filter(|_| false)"),
    ("call: a callee's init is one whatever it returns", I, "direct || outcomes.iter().all(|outcome| outcome.ready.contains(place))", "direct || !place.0.is_empty()"),
    ("call: a returned object is ready", I, "leaves.returned.insert(held.clone(), site.clone());", ""),
    ("call: an object left in memory is ready", I, "leaves.lost.entry(key).or_insert(site);", "let _ = (key, site);"),
    ("call: the body of a function with a `goto` is taken as read", I, "        state.ready.clear();\n        state.results.clear();", "        state.results.clear();"),
    ("call: what a call through a pointer is handed is forgotten", I, "return Reach::Met;\n                }\n            } else if", "return Reach::Stored;\n                }\n            } else if"),
    ("call: two callers' states are the first's", I, "entry.join(&state);", "let _ = &state;"),
    ("use: one of a field nothing initialises is admitted", I, "} else if !begun.contains(&key) {", "} else if false {"),
    ("use: a raw object of another path is not asked for", I, "if let Some(raw) = anywhere.get(&key) {", "if let Some(raw) = anywhere.get(&key).filter(|_| false) {"),
    ("use: a wait is none", I, "            roles.wait.as_str(),\n", ""),
    ("use: a signal is none", I, "            &roles.signal,\n", ""),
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
