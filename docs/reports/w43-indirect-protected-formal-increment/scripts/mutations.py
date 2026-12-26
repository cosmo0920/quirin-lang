#!/usr/bin/env python3
"""Card W43-INDIRECT-PROTECTED-FORMAL-INCREMENT: remove each check of
protected_pointee_step.rs in turn and require a control to fail.

Usage: mutations.py OUT_DIR [NAME...]   (worktree root, inside the toolchain env)

The first entry is the base behaviour (the clause hook never asked). Inputs are
restored by rewriting their bytes, and a green run follows the last mutation.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
MODULE = SRC / "protected_pointee_step.rs"
HOOK = SRC / "legacy_scalar_statement_forms.rs"
FORMS = SRC / "scalar_statement_forms.rs"
READER = SRC / "typed_access_path.rs"

POINTER_CLASS = ("return Some(Destination::Pointer);\n    }\n    if is_scalar(node)",
                 "return None;\n    }\n    if is_scalar(node)")
READER_SCALAR = ("|| self.scalar(node)\n            || (pointer_read && !store",
                 "|| self.scalar(node)\n            || store\n            || (pointer_read && !store")
# Removing one of two redundant checks survives by design.
EXPECTED_SURVIVORS = {"pointer-place-one-check"}

MUTATIONS = [
    ("base-behaviour", HOOK, "let gated = !statement &&", "let gated = false && !statement &&"),
    ("no-reconsideration-check", HOOK, "if gated\n            && !crate", "if false && gated\n            && !crate"),
    ("name-counts-as-pointee", MODULE, "Reach::Pointee | Reach::Arrow);", "Reach::Pointee | Reach::Arrow | Reach::Name);"),
    ("elsewhere-counts-as-pointee", MODULE, "Reach::Pointee | Reach::Arrow);", "Reach::Pointee | Reach::Arrow | Reach::Elsewhere);"),
    ("any-form", MODULE, "(*form == Form::Step && pointee(*reach))", "((*form == Form::Step || true) && pointee(*reach))"),
    ("no-pointee-needed", MODULE, "operands.iter().any(|(_, reach)| pointee(*reach))\n        && ", ""),
    ("no-group-reader", MODULE, "if !written_in_parentheses(texts).is_disjoint(protected) {", "if false && !written_in_parentheses(texts).is_disjoint(protected) {"),
    ("redeclared-name", MODULE, "declarations.len() == 1", "!declarations.is_empty()"),
    # Two checks refuse a pointer-typed place, each alone enough: rule 41's
    # `scalar_class` and the typed reader's scalar test.
    ("pointer-place-one-check", FORMS, *POINTER_CLASS),
    ("pointer-place-both-checks", FORMS, *POINTER_CLASS, READER, *READER_SCALAR),
]


def run(log):
    base = ["cargo", "test", "-p", "qcore-c-gateway"]
    text, code = "", 0
    for command in (base + ["--lib", "--", "protected_pointee_step", "scalar_statement_forms"],
                    base + ["--test", "protected_pointee_step", "--", "--test-threads", "3"]):
        done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        text += "\n".join(l for l in done.stdout.splitlines()
                          if "legacy-source-extension" not in l) + "\n"
        code = code or done.returncode
    log.write_text(text)
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))
    built = "could not compile" not in text
    return code, built, failed


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    survived = 0
    for name, *edits in MUTATIONS:
        if sys.argv[2:] and name not in sys.argv[2:]:
            continue
        originals = {}
        try:
            for path, old, new in zip(*[iter(edits)] * 3):
                originals[path] = path.read_bytes()
                text = originals[path].decode()
                assert text.count(old) == 1, (name, text.count(old))
                path.write_bytes(text.replace(old, new).encode())
            code, built, failed = run(out / f"{name}.log")
        finally:
            for path, original in originals.items():
                path.write_bytes(original)
                assert path.read_bytes() == original
        caught = built and code != 0 and failed
        survived += not caught and name not in EXPECTED_SURVIVORS
        print(f"{name}: {'caught' if caught else 'SURVIVED' if built else 'NOT BUILT'} {failed}", flush=True)
    code, _, failed = run(out / "green.log")
    print(f"green: exit {code} {failed}")
    return 1 if survived or code else 0


if __name__ == "__main__":
    sys.exit(main())
