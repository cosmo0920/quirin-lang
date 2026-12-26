#!/usr/bin/env python3
"""Card FORMAL-MUTATION-PARENTHESISED-MEMBER-WRITE: remove each check of the
parenthesised member write in turn and require a control to fail.

Usage: mutations.py OUT_DIR [NAME...]   (worktree root, inside the toolchain env)

The first entry is the base behaviour (the statement hook never asked). Inputs are
restored by rewriting their bytes, and a green run follows the last mutation.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
MODULE = SRC / "protected_pointee_step.rs"
HOOK = SRC / "legacy_parenthesised_member_write.rs"
INDEX = SRC / "typed_access_path.rs"

ASSIGNMENT = ("(pairs > 0 && kind(node) == \"BinaryOperator\" && node[\"opcode\"].as_str() == Some(\"=\"))",
              "(pairs > 0)")
DECIDE = "form == Form::Assignment && reach == Reach::Arrow && scalar_place && !value_writes"
GROUP = (") && written_in_parentheses(texts).is_disjoint(protected))\n    .then_some(pairs)",
         ") && (true || written_in_parentheses(texts).is_disjoint(protected)))\n    .then_some(pairs)")
VALUE = (DECIDE, "form == Form::Assignment && reach == Reach::Arrow && scalar_place && (true || !value_writes)")
# Survivors by design: a later check refuses the same statement.
EXPECTED_SURVIVORS = set()

MUTATIONS = [
    ("base-behaviour", HOOK, 'if first.text != "("', 'if true || first.text != "("'),
    ("any-reach", MODULE, DECIDE, "form == Form::Assignment && (true || reach == Reach::Arrow) && scalar_place && !value_writes"),
    ("name-reach", MODULE, DECIDE, "form == Form::Assignment && matches!(reach, Reach::Arrow | Reach::Name) && scalar_place && !value_writes"),
    ("pointer-or-volatile-place", MODULE, DECIDE, "form == Form::Assignment && reach == Reach::Arrow && (true || scalar_place) && !value_writes"),
    ("writing-value", MODULE, *VALUE),
    ("no-group-reader", MODULE, *GROUP),
    ("not-an-assignment", MODULE, *ASSIGNMENT),
    ("no-cell-step-check", HOOK, "|| (self.cell_statement_step(&plain).is_some()", "|| (false && self.cell_statement_step(&plain).is_some()"),
    ("no-counter-check", HOOK, "declared_counters(self.contracts).contains(&member.text)", "declared_counters(self.contracts).contains(\"\")"),
    ("matching-always-raised", INDEX, "[] if self.in_parentheses.get() =>", "[] if true || self.in_parentheses.get() =>"),
    ("matching-never-raised", INDEX, "[] if self.in_parentheses.get() =>", "[] if false && self.in_parentheses.get() =>"),
    ("refused-lowering-kept", HOOK, "if super::cast_semantics_route::refuses(&lowered)", "if false && super::cast_semantics_route::refuses(&lowered)"),
]


def run(log):
    base = ["cargo", "test", "-p", "qcore-c-gateway"]
    text, code = "", 0
    for command in (base + ["--lib", "--", "protected_pointee_step", "scalar_statement_forms"],
                    base + ["--test", "parenthesised_member_write", "--test", "protected_pointee_step", "--", "--test-threads", "2"]):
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
