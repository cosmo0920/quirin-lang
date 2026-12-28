#!/usr/bin/env python3
"""Cards MAY-ALIAS-FILE-SCOPE-NAME and MAY-ALIAS-LOADED-POINTER: remove each new check in turn and require a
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
SUITES = {
    "file": [GATEWAY + ["--test", "file_scope_record_alias"]],
    "loaded": [GATEWAY + ["--test", "loaded_pointer_alias"]],
    "both": [GATEWAY + ["--test", "file_scope_record_alias", "--test", "loaded_pointer_alias"]],
    "deep": [GATEWAY + ["--test", "cg30_dialects_flags_types"]],
    "lib": [GATEWAY + ["--lib", "--", "source_record_reads", "the_shared_access_vectors_hold"]],
}

MUTATIONS = [
    ("file", "file-scope-relates-to-nothing", ALIAS, "(Name(File), _) | (Name(Own) | NameToLoad, File) => true,", "(Name(File), _) | (Name(Own) | NameToLoad, File) => false,"),
    ("file", "file-scope-release-forgotten", ALIAS, "(Name(File), _) | (Name(Own) | NameToLoad, File) => true,", "(Name(File), _) => true,\n        (Name(Own) | NameToLoad, File) => false,"),
    ("loaded", "loaded-relates-to-nothing", ALIAS, "(NameToLoad, Own) | (Loaded, _) => true,", "(NameToLoad, Own) | (Loaded, _) => false,"),
    ("loaded", "the-loading-name-forgotten", ALIAS, "(NameToLoad, Own) | (Loaded, _) => true,", "(NameToLoad, Own) => false,\n        (Loaded, _) => true,"),
    ("both", "every-record-is-one", READS, "    one == other || *one == ClangPointee::Unread", "    true || one == other || *one == ClangPointee::Unread"),
    ("both", "an-unread-type-is-unrelated", READS, "one == other || *one == ClangPointee::Unread || *other == ClangPointee::Unread", "one == other"),
    ("file", "a-shadowed-name-is-itself", READS, "            && !(self.own.contains(name) && self.file_scope.contains(name));", "            ;"),
    ("both", "a-dereference-unread", READS, "Some(\"*\") => {\n                if let Some(base) = inner.first() {\n                    self.note(base, true);\n                    self.operand(base);", "Some(\"*\") => {\n                if let Some(base) = inner.first() {\n                    self.operand(base);"),
    ("both", "an-arrow-unread", READS, "Some(true) => {\n                if let Some(base) = inner.first() {\n                    self.note(base, true);\n                    self.operand(base);", "Some(true) => {\n                if let Some(base) = inner.first() {\n                    self.operand(base);"),
    ("both", "an-element-unread", READS, "                    self.note(operand, first);\n", ""),
    ("both", "an-argument-unread", READS, "                    self.argument(argument);\n", "                    let _ = argument;\n"),
    ("both", "an-interior-argument-unread", READS, "        } else {\n            self.interior(node);\n        }\n    }", "        }\n    }"),
    ("loaded", "an-address-is-no-object", READS, "Some(\"&\")) => {\n                self.interior(node);\n                return;", "Some(\"&\")) => {\n                return;"),
    ("both", "sizeof-reads", READS, "\"UnaryExprOrTypeTraitExpr\" | \"OffsetOfExpr\" => return,", "\"OffsetOfExpr\" => return,"),
    ("loaded", "any-element-is-exact", READS, "let first = inner.iter().any(is_zero);", "let first = true;"),
    ("loaded", "no-element-is-exact", READS, "let first = inner.iter().any(is_zero);", "let first = false;"),
    ("loaded", "a-view-is-its-name", READS, "(self.loading || viewed)", "self.loading"),
    ("loaded", "the-loading-name-is-typed", READS, "(self.loading || viewed)", "viewed"),
    ("loaded", "no-provenance", READS, "if read.bound_name && super::distinct_by_provenance", "if false && read.bound_name && super::distinct_by_provenance"),
    ("loaded", "no-inequality", READS, "if read.comparable && super::distinct_by_guard", "if false && read.comparable && super::distinct_by_guard"),
    ("file", "a-file-scope-inequality-discharges", READS, "                && peers.iter().all(|peer| !walk.file_scope.contains(peer)),", "                ,"),
    ("lib", "the-node-s-own-release-forgotten", READS, "|| (read.after_own_release && own.iter().any(|name| name == peer))", "|| (false && read.after_own_release && own.iter().any(|name| name == peer))"),
    ("both", "every-read-follows-the-release", READS, "        .any(|&id| repeats(cfg, &nodes, id) || !read_first(cfg, id, read, peers, calls))", "        .any(|&id| true || repeats(cfg, &nodes, id) || !read_first(cfg, id, read, peers, calls))"),
    ("both", "every-read-precedes-the-release", READS, "        .any(|&id| repeats(cfg, &nodes, id) || !read_first(cfg, id, read, peers, calls))", "        .any(|&id| false && (repeats(cfg, &nodes, id) || !read_first(cfg, id, read, peers, calls)))"),
    ("file", "a-loop-on-the-line-unread", READS, "        .any(|&id| repeats(cfg, &nodes, id) || !read_first", "        .any(|&id| !read_first"),
    ("loaded", "an-operand-follows-its-call", READS, "                || within(call.span)\n", ""),
    ("both", "the-text-orders-one-expression", READS, "read.statement.end <= call.span.0", "read.at <= call.span.0"),
    ("loaded", "a-returning-block-is-any-block", READS, "        .is_some_and(|last| kind(last) == \"ReturnStmt\")\n        && !jumps(block)", "        .is_some()\n        && !jumps(block)"),
    ("loaded", "a-jump-stays-in-its-block", READS, "        && !jumps(block)", "        && (jumps(block) || true)"),
    ("loaded", "no-block-returns", READS, "                if is_left_by_return(node) {", "                if false && is_left_by_return(node) {"),
    ("loaded", "a-returning-block-forgets-its-reads", READS, "|| call.returns.is_some_and(|block| !within(block))", "|| call.returns.is_some()"),
    ("deep", "a-definition-with-no-index-points-to-no-record", READS, "is_some_and(|one| points_to_no_record(&one))", "is_some_and(|one| true || points_to_no_record(&one))"),
    ("deep", "a-definition-with-no-index-is-never-read", READS, "is_some_and(|one| points_to_no_record(&one))", "is_some_and(|one| false && points_to_no_record(&one))"),
    ("lib", "an-unread-function-is-related-to-nothing", READS, "            unread(cfg, released);", "            let _ = (&cfg, &released, unread as fn(&mut LegacyCfg, BTreeSet<String>));"),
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
