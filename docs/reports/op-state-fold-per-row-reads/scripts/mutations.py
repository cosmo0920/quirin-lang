#!/usr/bin/env python3
"""Card OP-STATE-FOLD-PER-ROW-READS: remove each recording site, each carrier of
a record and each check of the fold in turn, and require a control to fail.

Usage: mutations.py OUT_DIR [NAME...]   (worktree root, inside the toolchain env)

Inputs are restored by rewriting their bytes, and a green run follows the last
mutation.
"""

import pathlib
import re
import subprocess
import sys

GATEWAY = pathlib.Path("crates/qcore-c-gateway/src")
HELD = GATEWAY / "legacy_held_states.rs"
RECORD = GATEWAY / "contract_dependencies.rs"
LOG = pathlib.Path("crates/qcore-schemas/src/contract_consultation.rs")
FOLD = pathlib.Path("crates/qcore-audit/src/callback_member_fold.rs")
FIELD = pathlib.Path("crates/qcore-audit/src/contract_dependencies.rs")

MUTATIONS = [
    # The recording sites.
    ("read-member-unrecorded", HELD, "        state_read(function, &held.declaration, Some(key), None);\n        match &held.state", "        match &held.state"),
    ("read-discriminant-unrecorded", HELD, "        state_read(function, &held.declaration, Some(key), Some(decided));\n", "        let _ = decided;\n"),
    ("take-owned-member-unrecorded", HELD, "                state_read(function, &held.declaration, None, None);\n", ""),
    ("other-kind-unrecorded", HELD, "            state_read(function, &held.declaration, Some(key), None);\n            return None;", "            return None;"),
    ("a-new-unrecorded-method", HELD, "    /// Whether no object has a state.", "    pub(super) fn peek(&self) -> Option<&ObjectState> {\n        self.held.values().next().map(|held| &held.state)\n    }\n\n    /// Whether no object has a state."),
    # The carriers of a record.
    ("no-log", RECORD, "    contract_consultation::note_state_read(&read);\n    with_recorder", "    with_recorder"),
    ("no-direct-record", RECORD, "            .state_reads\n            .insert(read);", "            .state_reads\n            .clone_from(&BTreeSet::new());\n        let _ = &read;"),
    ("rollback-drops-reads", LOG, "            && !since.state_reads.is_empty()", "            && since.state_reads.is_empty()"),
    ("absorb-drops-reads", LOG, "        self.state_reads.extend(other.state_reads.iter().cloned());\n", ""),
    ("unrecorded-drops-reads", RECORD, "                for read in &discarded.state_reads {", "                for read in &BTreeSet::<StateRead>::new() {\n                    let _ = &discarded;"),
    ("unit-level-reads-dropped", RECORD, "                record.unit_state_reads.insert(read);", "                drop(read);"),
    ("replay-reads-dropped", RECORD, "    record.unit_state_reads.extend(reads);", "    drop(reads);"),
    ("absorbed-unit-reads-dropped", RECORD, "            .extend(delta.unit_state_reads.iter().cloned());", "            .extend(BTreeSet::<StateRead>::new());"),
    # The row's list.
    ("helpers-reads-dropped", RECORD, "                queue.extend(callers.get(current).into_iter().flatten().copied());", "                let _ = &callers;"),
    ("only-inferred-helpers-followed", RECORD, "                && (!in_force(environment, &name)\n                    || record.inferred", "                && (record.inferred"),
    ("unit-reads-reach-no-row", RECORD, "                        .filter(|read| dependencies.declarations.contains(&read.declaration))", "                        .filter(|_| false)"),
    ("unrecorded-work-reads-nothing", RECORD, "                    state_reads = None;", "                    let _ = &state_reads;"),
    ("unrecorded-work-publishes-a-list", FIELD, "    if let Some(reads) = &dependencies.state_reads\n", "    if let Some(reads) = &Some(dependencies.state_reads.clone().unwrap_or_default())\n"),
    ("empty-list-not-written", FIELD, "        && (!reads.is_empty()\n", "        && (!reads.is_empty() || false)\n        && (!reads.is_empty()\n"),
    # The fold.
    ("missing-list-reads-nothing", FOLD, "    let Some(recorded) = recorded else {\n        return dependencies", "    let Some(recorded) = recorded else {\n        if true {\n            return Vec::new();\n        }\n        return dependencies"),
    ("missing-values-stand", FOLD, "            ReadValues::Unrecorded => stable.rewrites.is_empty() && stable.flags.is_empty(),", "            ReadValues::Unrecorded => true,"),
    ("other-rewrites-stand", FOLD, "                    .all(|value| decided.contains(&read(value)))", "                    .all(|value| true || decided.contains(&read(value)))"),
    ("mask-ignored", FOLD, "                let read = |value: i64| value & !(*mask as i64);", "                let read = |value: i64| value | (*mask as i64 & 0);"),
    ("unkept-member-stands", FOLD, "        let Some(Ok(stable)) = run else {\n            return false;", "        let Some(Ok(stable)) = run else {\n            return true;"),
    ("every-reads-nothing", FOLD, "                every(&read.declaration, ReadValues::AsConstructed)", "                every(\"\", ReadValues::AsConstructed)"),
]


def run(log):
    commands = [
        ["cargo", "test", "--no-fail-fast", "-p", "qcore-schemas", "-p", "qcore-c-gateway",
         "-p", "qcore-audit", "--lib", "--", "--test-threads", "2",
         "held_states", "contract_consultation", "contract_dependencies", "callback_member_fold"],
    ]
    text, code = "", 0
    for command in commands:
        done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        text += done.stdout + "\n"
        code = code or done.returncode
    log.write_text(text)
    failed = sorted({name.rsplit("::", 1)[-1] for name in re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)})
    return code, "could not compile" not in text, failed


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    bad = 0
    for name, path, old, new in MUTATIONS:
        if sys.argv[2:] and name not in sys.argv[2:]:
            continue
        original = path.read_bytes()
        try:
            text = original.decode()
            assert text.count(old) == 1, (name, text.count(old))
            path.write_bytes(text.replace(old, new).encode())
            code, built, failed = run(out / f"{name}.log")
        finally:
            path.write_bytes(original)
            assert path.read_bytes() == original
        caught = built and code != 0 and failed
        bad += not caught
        print(f"{name}: {'caught' if caught else 'SURVIVED' if built else 'NOT BUILT'} {', '.join(failed)}", flush=True)
    code, _, failed = run(out / "baseline.log")
    print(f"baseline: exit {code} {failed}", flush=True)
    return 1 if bad or code else 0


if __name__ == "__main__":
    sys.exit(main())
