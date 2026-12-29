#!/usr/bin/env python3
"""Cards MAY-ALIAS-POINTER-MEMBER-TEST and MAY-ALIAS-RELEASED-PLACE: remove each new check in turn and require a
control to fail.

Usage: mutations.py OUT_DIR [SUITE|NAME...]   (worktree root, inside the toolchain env)

Each mutation runs its suite. Inputs are restored by rewriting
their bytes, and a green run of every suite follows the last mutation.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
ALIAS = SRC / "may_alias.rs"
READS = SRC / "legacy_source_record_reads.rs"

GATEWAY = ["cargo", "test", "-p", "qcore-c-gateway", "--no-fail-fast"]
TRANSFER = SRC / "legacy_transfer.rs"
SUITES = {
    "test": [GATEWAY + ["--test", "pointer_member_test_alias"]],
    "place": [GATEWAY + ["--test", "released_place_alias"]],
    "names": [GATEWAY + ["--test", "may_alias_boundary"]],
    "corpus": [GATEWAY + ["--test", "adversarial_never_safe"]],
    "lib": [GATEWAY + ["--lib", "--", "source_record_reads", "the_shared_access_vectors_hold"]],
}

MUTATIONS = [
    # MAY-ALIAS-POINTER-MEMBER-TEST
    ("test", "two-names-relate-to-nothing", ALIAS, "(Name(Own), Own) => true,", "(Name(Own), Own) => false,"),
    ("corpus", "two-names-relate-to-nothing-in-the-corpus", ALIAS, "(Name(Own), Own) => true,", "(Name(Own), Own) => false,"),
    ("lib", "two-names-relate-to-nothing-in-the-vectors", ALIAS, "(Name(Own), Own) => true,", "(Name(Own), Own) => false,"),
    ("test", "a-file-scope-peer-withholds-the-inequality", READS, "        for (comparable, peers) in [(true, named), (false, others)] {", "        let split = others.is_empty();\n        for (comparable, peers) in [(split, named), (false, others)] {"),
    ("test", "an-inequality-of-an-element-counts", READS, "if bound_name && read.exact {", "if bound_name {"),
    ("test", "no-provenance", READS, "if read.bound_name && super::distinct_by_provenance", "if false && read.bound_name && super::distinct_by_provenance"),
    ("names", "no-operand-is-placed-at-its-call", READS, "            let (nodes, after_own_release) = finer\n", "            let (nodes, after_own_release) = (finer && false)\n"),
    ("lib", "a-call-with-no-node-is-placed-at-its-twin", READS, "alike.len() <= nodes.len()", "(alike.len() <= nodes.len() || true)"),
    ("test", "a-loop-on-the-line-unread", READS, "!(structured && read.statement.repeated.is_none())", "!structured"),
    ("test", "a-label-on-the-line-unread", READS, "self.jumps |= kind(node) == \"LabelStmt\";", "self.jumps |= false;"),
    ("test", "a-node-behind-a-later-call-stays", READS, "    nodes.retain(|id| !behind.contains(id));", "    let _ = behind;"),
    ("test", "the-other-arm-of-a-test", READS, "tests.contains(&id) && edge == arm.edge", "tests.contains(&id) && edge != arm.edge"),
    ("test", "no-arm-of-a-test", READS, "if alike == 1 && !tests.is_empty() {", "if false && alike == 1 && !tests.is_empty() {"),
    ("test", "a-call-in-a-loop-only-follows", READS, "(read.statement.repeated.is_none() && read.statement.end <= call.span.0)", "(read.statement.end <= call.span.0)"),
    # MAY-ALIAS-RELEASED-PLACE
    ("place", "a-place-relates-to-nothing", ALIAS, "ReleasedThrough::Place => true,", "ReleasedThrough::Place => false,"),
    ("corpus", "a-place-relates-to-nothing-in-the-corpus", ALIAS, "ReleasedThrough::Place => true,", "ReleasedThrough::Place => false,"),
    ("lib", "a-place-relates-to-nothing-in-the-vectors", ALIAS, "ReleasedThrough::Place => true,", "ReleasedThrough::Place => false,"),
    ("place", "a-released-place-is-forgotten", TRANSFER, ".chain(node.source_releases.iter().map(String::as_str))", ".chain(node.source_releases.iter().take(0).map(String::as_str))"),
    ("place", "a-route-of-its-own-asks-nothing", TRANSFER, "    super::source_record_reads::require(\n        function,\n        node,\n        &state,\n        &context.caller_sites,\n        alias,\n        diagnostics,\n    );\n    // Card SLOT-MOVE", "    // Card SLOT-MOVE"),
    ("place", "a-place-is-of-every-record", READS, "records.iter().any(|one| may_be_one(one, &read.pointee))", "records.iter().any(|one| true || may_be_one(one, &read.pointee))"),
    ("place", "a-view-of-a-name-is-the-name", READS, "        let named = kind(node) == \"DeclRefExpr\"\n            && records", "        let named = kind(node) == \"DeclRefExpr\"\n            || records"),
    ("place", "a-release-if-heap-unread", READS, "Some(ResourceParameterMode::Released { .. } | ResourceParameterMode::ReleasedIfHeap { .. })", "Some(ResourceParameterMode::Released { .. })"),
    ("place", "a-place-follows-every-read-of-its-line", READS, "call.places.contains(peer) && node.source_releases.contains(peer)", "false && call.places.contains(peer) && node.source_releases.contains(peer)"),
    ("lib", "an-unread-body-releases-no-place", READS, "node.source_releases = vec![UNREAD_PLACE.to_owned()];", "node.source_releases = Vec::new();"),
    ("lib", "a-release-no-call-shows-is-forgotten", READS, "at.entry(id).or_default().insert(UNREAD_PLACE.to_owned());", "let _ = (id, UNREAD_PLACE);"),
]


def run(reader, log):
    text, code = "", 0
    for command in SUITES[reader]:
        done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        text += done.stdout
        code = code or done.returncode
    log.write_text(text)
    return code, "could not compile" not in text, sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    bad, readers = 0, []
    for reader, name, path, old, new in MUTATIONS:
        if sys.argv[2:] and not {name, reader} & set(sys.argv[2:]):
            continue
        if reader not in readers:
            readers.append(reader)
        original = path.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, (name, text.count(old))
        try:
            path.write_bytes(text.replace(old, new).encode())
            code, built, failed = run(reader, out / f"{name}.log")
        finally:
            path.write_bytes(original)
            assert path.read_bytes() == original
        caught = built and code != 0 and failed
        bad += not caught
        print(f"{reader} {name}: {'caught' if caught else 'SURVIVED' if built else 'NOT BUILT'} {failed}", flush=True)
    for reader in readers:
        code, _, failed = run(reader, out / f"green-{reader}.log")
        bad += code != 0
        print(f"{reader} green: exit {code} {failed}", flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
