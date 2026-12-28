#!/usr/bin/env python3
"""Remove each new check of PARALLEL-RACE-UNREAD-PLAIN-USES in turn.

Run from the root of a scratch copy of the repository: it edits the sources in
place and puts them back. usage: mutations.py LOG_DIR [NAME ...]
"""

import pathlib
import re
import subprocess
import sys

RACE = pathlib.Path("crates/qcore-c-gateway/src/parallel_race.rs")
CORE = pathlib.Path("crates/qcore-core/src/parallel_race.rs")
COMMAND = ["cargo", "test", "-p", "qcore-c-gateway", "--lib", "--", "parallel_race", "--test-threads", "2"]

MUTATIONS = [
    # The extractor.
    ("second-operand-is-an-address", RACE, "Preceding::Value => Some(false),", "Preceding::Value => Some(true),"),
    ("double-and-is-an-address", RACE, "more => Some(more % 2 == 1),", "_ => Some(true),"),
    ("cast-or-value-is-a-value", RACE, "Preceding::Unclear => None,", "Preceding::Unclear => Some(false),"),
    ("element-write-is-a-read", RACE, "if subscripted && written {", "if false && subscripted && written {"),
    ("pointee-write-is-a-member-write", RACE, "written && (stepped ||", "written && (true || stepped ||"),
    ("pointee-write-unread", RACE, "let through = written_through(tokens, start, end);", "let through = false && written_through(tokens, start, end);"),
    ("kept-address-is-silent", RACE, "            _ => return MemberUse::Unread(UnreadCause::KeptAddress),", "            _ => return MemberUse::Accesses(Vec::new()),"),
    ("passed-address-is-a-read", RACE, "vec![AccessKind::AddressPassed]", "vec![AccessKind::Read]"),
    ("sum-of-an-address-is-passed", RACE, "Around::Call if whole =>", "Around::Call if whole || true =>"),
    ("dereferenced-address-is-a-read", RACE, "(true, true) if is_write_context", "(true, true) if false && is_write_context"),
    ("dereferenced-address-unread", RACE, "(true, _) => AccessKind::WriteThrough,", "(true, _) => AccessKind::Read,"),
    ("grouped-address-element", RACE, "if is_write_context(tokens, start, element) {", "if false && is_write_context(tokens, start, element) {"),
    ("comparison-keeps-the-address", RACE, "        if is_comparison(tokens, start, end) {", "        if false && is_comparison(tokens, start, end) {"),
    ("chain-address-is-silent", RACE, "    if only_compared(tokens, start) {", "    if address_taken(tokens, start) == Some(true) {"),
    ("arguments-skipped", RACE, "            if let Some(roles) = roles {", "            if let Some(roles) = roles.filter(|_| false) {"),
    ("roles-are-accesses", RACE, "(!roles.contains(&argument))", "(true || !roles.contains(&argument))"),
    ("size-operand-is-an-access", RACE, "                if !arg_has_array_subscript(&tokens[at + 1..end]) {", "                if false && !arg_has_array_subscript(&tokens[at + 1..end]) {"),
    ("shift-assignment-is-a-read", RACE, "=> shifted,", "=> shifted && false,"),
    # The report.
    ("guarded-indirect-passes", CORE, "(false, None) => ParallelVerdict::Unknown,", "(false, None) => ParallelVerdict::Safe,"),
    ("immutable-indirect-passes", CORE, "AccessKind::WriteThrough | AccessKind::AddressPassed => ParallelVerdict::Unknown,", "AccessKind::WriteThrough | AccessKind::AddressPassed => ParallelVerdict::Safe,"),
    ("confined-indirect-passes", CORE, "        None => ParallelVerdict::Unknown,", "        None => ParallelVerdict::Safe,"),
    ("uncovered-indirect-passes", CORE, "if kind.is_indirect() && !some_lock_held {", "if false && kind.is_indirect() && !some_lock_held {"),
    ("conflict-indirect-passes", CORE, "    if first.may_write() || second.may_write() {", "    if false && (first.may_write() || second.may_write()) {"),
    ("refusals-dropped", CORE, "worker_refusals.iter().chain(&master_refusals)", "worker_refusals.iter().chain(&master_refusals).take(0)"),
    ("worker-refusals-dropped", CORE, "        worker_refusals.insert(func, refused);", "        let _ = refused;"),
    ("master-refusals-dropped", CORE, "        master_refusals.insert(caller, refused);", "        let _ = refused;"),
]


def run(log):
    done = subprocess.run(COMMAND, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    log.write_text(done.stdout)
    built = "could not compile" not in done.stdout
    return done.returncode, built, sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", done.stdout, re.M)))


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    bad = 0
    chosen = [m for m in MUTATIONS if not sys.argv[2:] or m[0] in sys.argv[2:]]
    for name, path, old, _ in chosen:
        assert path.read_text().count(old) == 1, (name, path.read_text().count(old))
    for name, path, old, new in chosen:
        original = path.read_bytes()
        try:
            path.write_bytes(original.decode().replace(old, new).encode())
            code, built, failed = run(out / f"{name}.log")
        finally:
            path.write_bytes(original)
        caught = built and code != 0 and failed
        bad += not caught
        names = [test.rsplit("::", 1)[-1] for test in failed]
        print(f"{name}: {'caught' if caught else 'SURVIVED' if built else 'NOT BUILT'} {names}", flush=True)
    code, _, failed = run(out / "green.log")
    bad += code != 0
    print(f"green: exit {code} {failed}", flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
