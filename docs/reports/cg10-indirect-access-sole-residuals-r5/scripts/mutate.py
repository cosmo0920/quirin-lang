#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Apply each rule 78a mutation, run its controls, restore the bytes.

Usage: mutate.py OUT.log. Exit 1 when a mutation survives or the final
baseline fails. Run it through scripts/gate_slot.py build.
"""
import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
MODULE = SRC / "pointer_pair_scalar.rs"
MUTATIONS = [
    ("null-subtrahend-admitted", MODULE,
     "(_, Operand::Load, Operand::Load) => true,",
     "(_, Operand::Load, Operand::Load) => true,\n        (Operator::Difference, Operand::Load, Operand::Null) => true,"),
    ("other-operand-admitted", MODULE,
     "        _ => false,\n    }\n}\n\n/// The pointer under",
     "        (_, Operand::Load, Operand::Other) => true,\n        _ => false,\n    }\n}\n\n/// The pointer under"),
    ("subscript-and-member-obligations-dropped", MODULE,
     '        "MemberExpr" | "ArraySubscriptExpr" => {\n            reader.path(bare, false, true)?;',
     '        "MemberExpr" | "ArraySubscriptExpr" => {'),
    ("offset-integer-not-read", MODULE,
     "        reader.expression(offset)?;\n", "        let _ = offset;\n"),
    ("bare-negation-not-read", MODULE,
     '("UnaryOperator", "!", [only])', '("UnaryOperator", "!!", [only])'),
    ("statement-hook-off", SRC / "typed_access_path.rs",
     "        reader.pointer_pairs = true;", "        reader.pointer_pairs = false;"),
    ("actual-hook-off", SRC / "typed_access_positions.rs",
     "        reader.pointer_pairs = true;", "        reader.pointer_pairs = false;"),
]


def controls() -> list[str]:
    failed = []
    for args in (["--lib", "pointer_pair_scalar"],
                 ["--test", "indirect_access_sole_residuals_r3", "rule_78a"]):
        run = subprocess.run(["cargo", "test", "-p", "qcore-c-gateway", *args],
                             capture_output=True, text=True)
        text = run.stdout + run.stderr
        if "test result:" not in text:
            return ["DID NOT COMPILE\n" + text[-1500:]]
        failed += re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)
    return failed


def main() -> int:
    lines, bad = [], False
    for name, path, old, new in MUTATIONS:
        before = path.read_bytes()
        text = before.decode()
        assert text.count(old) == 1, (name, text.count(old))
        path.write_bytes(text.replace(old, new).encode())
        try:
            failed = controls()
        finally:
            path.write_bytes(before)
        assert path.read_bytes() == before
        caught = bool(failed) and not failed[0].startswith("DID NOT")
        bad |= not caught
        lines.append(f"{name}: {'caught by ' + ', '.join(failed) if caught else 'NOT CAUGHT ' + ' '.join(failed)}")
        print(lines[-1], flush=True)
    failed = controls()
    bad |= bool(failed)
    lines.append(f"baseline after the last mutation: {'pass' if not failed else failed}")
    print(lines[-1])
    pathlib.Path(sys.argv[1]).write_text("\n".join(lines) + "\n")
    return int(bad)


sys.exit(main())
