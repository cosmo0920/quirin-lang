#!/usr/bin/env python3
"""Mutate each new check of rule 68b; a control must fail for each one.

Usage: run_mutations.py WORKTREE RUNNER [ARG...]
RUNNER [ARG...] prefixes `cargo test ...` (the toolchain and slot wrappers).
Every source is restored from the text read at the start.
"""
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(sys.argv[1]).resolve()
SRC = ROOT / "crates/qcore-c-gateway/src"
M = "defined_alias_member.rs"
T = "typed_field_access.rs"
A = "aggregate_store.rs"
MUTATIONS = [
    ("hook removed (the base's answer)", A, [
        ('|| model.defined_alias_pointer_field(tag, field);',
         ';'),
    ]),
    ('object-alias premise dropped', M, [
        ('object_alias && one_star && plain',
         'one_star && plain'),
    ]),
    ('one-star premise dropped', M, [
        ('object_alias && one_star && plain',
         'object_alias && plain'),
    ]),
    ('qualifier premise dropped', M, [
        ('object_alias && one_star && plain',
         'object_alias && one_star'),
    ]),
    ('only-where-Opaque premise dropped', T, [
        ('&& self.classify_specifiers(specifiers, 0) == DeclaredType::Opaque\n',
         '\n'),
    ]),
    ('defining-alias arm dropped', T, [
        ('&& (self.is_non_pointer_object(specifiers, 0)\n',
         '&& (false\n'),
    ]),
    ('forward-and-defining arm dropped', T, [
        ('.get(*alias)\n                    .is_some_and(Option::is_some))',
         '.get(*alias)\n                    .is_some_and(|_| false))'),
    ]),
    ('disagreeing heads accepted', T, [
        ('.get(*alias)\n                    .is_some_and(Option::is_some))',
         '.get(*alias)\n                    .is_some_and(|_| true))'),
    ]),
    # The completeness guard and the clearing at a second definition cover for
    # each other (each alone survives, as for every sibling member class), so
    # they are mutated together.
    ('both second-definition guards dropped', T, [
        ('self.record_definition_is_complete(tag)\n            && self\n                .records\n                .get(tag)\n                .is_some_and(|record| record.defined_alias_pointer_fields',
         'self\n                .records\n                .get(tag)\n                .is_some_and(|record| record.defined_alias_pointer_fields'),
        ('                entry.defined_alias_pointer_fields.clear();\n',
         ''),
    ]),
]


def tests():
    out = ""
    ok = True
    for args in (["--lib", "defined_alias_member"],
                 ["--test", "call_result_indirect_destination"]):
        run = subprocess.run(
            sys.argv[2:] + ["cargo", "test", "-p", "qcore-c-gateway", *args],
            cwd=ROOT, capture_output=True, text=True, check=False)
        out += run.stdout + run.stderr
        ok = ok and run.returncode == 0
    return ok, out


def main():
    survived = 0
    ok, out = tests()
    print("unmutated:", "pass" if ok else "FAIL", flush=True)
    if not ok:
        print(out[-3000:])
        return 2
    for name, file, edits in MUTATIONS:
        path = SRC / file
        text = mutant = path.read_text(encoding="utf-8")
        for old, new in edits:
            if text.count(old) != 1:
                print(f"{name}: pattern found {text.count(old)} times")
                return 2
            mutant = mutant.replace(old, new)
        try:
            path.write_text(mutant, encoding="utf-8")
            ok, out = tests()
        finally:
            path.write_text(text, encoding="utf-8")
        failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", out, re.M)))
        if ok or not failed:
            survived += 1
            verdict = "SURVIVED" if ok else "NOT RUN (build error)"
        else:
            verdict = "caught by " + ", ".join(failed)
        print(f"{name}: {verdict}", flush=True)
    print("survived:", survived)
    return 1 if survived else 0


if __name__ == "__main__":
    sys.exit(main())
