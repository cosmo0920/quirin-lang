#!/usr/bin/env python3
"""Cards DECLARED-MEMBER-FILLED-BY-CALLEE (gap `fill`) and
DECLARED-MEMBER-WRITTEN-THROUGH-ANOTHER-TYPE (gap `view`): remove each new
check in turn and require a control to fail.

Usage: mutations.py OUT_DIR [GAP|NAME...]   (worktree root, inside the toolchain env)

Inputs are restored by rewriting their bytes, and a green run of every gap
follows the last mutation.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
WRITE = SRC / "declared_member_write.rs"
FILL = SRC / "legacy_declared_member_fill.rs"
BIRTH = SRC / "legacy_declared_member_birth.rs"
OBJECT = SRC / "legacy_declared_member_object.rs"
VIEW = SRC / "legacy_declared_member_view.rs"
USERS = SRC / "legacy_counted_users.rs"
FLOOR = SRC / "legacy_cell_write_floor.rs"
AGGREGATE = SRC / "aggregate_value.rs"

CARGO = [sys.executable, "scripts/gate_slot.py", "build", "--",
         "cargo", "test", "-p", "qcore-c-gateway", "--no-fail-fast"]
LIB = CARGO + ["--lib", "--", "declared_member"]
SUITES = {
    "fill": [LIB, CARGO + ["--test", "declared_member_fill", "--test", "descriptor_cell_protocols"]],
    "view": [LIB, CARGO + ["--test", "declared_member_view"]],
}

MUTATIONS = [
    ("fill", "escape-off", WRITE, "        && (handed.written || !(handed.read_only || handed.typed))", "        && (handed.written && !(handed.read_only || handed.typed))"),
    ("fill", "written-ignored", WRITE, "(handed.written || !(handed.read_only || handed.typed))", "!(handed.read_only || handed.typed)"),
    ("fill", "counter-fills-off", USERS, "                .chain(filled.into_iter()", "                .chain(filled.into_iter().filter(|_| false)"),
    ("fill", "cell-fills-off", FLOOR, "        unread_writes.extend(fills(", "        let _ = (fills("),
    ("fill", "conversion-hides-the-record", OBJECT, "self.typed(node) || parts.last().is_some_and(|inner| self.pointer(inner))", "self.typed(node)"),
    ("fill", "sum-designates-nothing", OBJECT, "self.typed(node) || parts.iter().any(|part| self.pointer(part))", "false"),
    ("fill", "allocator-by-contract-alone", FILL, "    index.aggregates.allocates(callee)\n        && contracts", "    (index.aggregates.allocates(callee) || true)\n        && contracts"),
    ("fill", "realloc-allocates", AGGREGATE, "has(\"AllocSizeAttr\") && !handed_a_pointer()", "has(\"AllocSizeAttr\") && (true || !handed_a_pointer())"),
    ("fill", "address-taken-is-new", BIRTH, "if taken || !own", "if (false && taken) || !own"),
    ("fill", "any-name-is-own", BIRTH, "if taken || !own", "if taken || (false && !own)"),
    ("fill", "other-actual-unread", BIRTH, "!own || elsewhere ||", "!own || (false && elsewhere) ||"),
    ("fill", "label-skipped", BIRTH, "matches!(kind(node), \"LabelStmt\" | \"CaseStmt\" | \"DefaultStmt\")", "matches!(kind(node), \"NoSuchStmt\")"),
    ("fill", "used-before-the-fill", BIRTH, "if mentions(sibling, id) > 0 && !tested {", "if false && mentions(sibling, id) > 0 && !tested {"),
    ("fill", "copied-cell-is-new", FILL, "newborn: !(objects.contents && copies)", "newborn: !(objects.contents && copies && false)"),
    ("fill", "repeated-typedef-first-only", AGGREGATE, "Some(first) if every.all(|other| other == first) => first,", "Some(first) if every.all(|other| other == first || true) => first,"),
    ("fill", "repeated-typedef-unread", AGGREGATE, "self.stored_repeated(name, depth + 1)", "{\n                    let _ = self.stored_repeated(name, depth + 1);\n                    Stored::Unread\n                }"),
    ("view", "kept-view-passes", WRITE, "    used == View::Kept\n", "    used == View::Kept && false\n"),
    ("view", "counter-views-off", USERS, "                .chain(viewed.into_iter()", "                .chain(viewed.into_iter().filter(|_| false)"),
    ("view", "cell-views-off", FLOOR, "        unread_writes.extend(views(&index, contracts, &objects));", "        let _ = views(&index, contracts, &objects);"),
    ("view", "integer-is-no-view", VIEW, "Some(\"BitCast\" | \"PointerToIntegral\" | \"AddressSpaceConversion\")", "Some(\"BitCast\" | \"AddressSpaceConversion\")"),
    ("view", "write-is-a-read", VIEW, "            _ => self.all(parts, View::Kept),\n        }\n    }", "            _ => self.all(parts, View::Read),\n        }\n    }"),
    ("view", "subscript-is-read", VIEW, "if at == 0 { View::Read } else { View::Kept }", "if at == 0 { View::Read } else { View::Read }"),
    ("view", "body-here-is-handed", VIEW, "if ends { View::Handed } else { View::Kept }", "if ends || true { View::Handed } else { View::Kept }"),
    ("view", "release-is-kept", VIEW, "if !with_indirect_call_unit(|unit| unit.bodies(callee) > 0).unwrap_or(true) {", "if false {"),
    ("view", "same-record-refused", VIEW, "                && !same\n", "                && (true || !same)\n"),
    ("view", "union-store-off", USERS, "                .chain(beside.into_iter()", "                .chain(beside.into_iter().filter(|_| false)"),
    ("view", "union-cell-store-off", FLOOR, "                    shared(place).map(|member| Write {", "                    shared(place).filter(|_| false).map(|member| Write {"),
    ("view", "union-address-off", USERS, "kept.extend(addresses(&index, self.contracts, &shared, true));", "let _ = (&mut kept, addresses(&index, self.contracts, &shared, true));"),
    ("view", "peer-depth", AGGREGATE, "            .any(|(tag, member)| self.member_reaches(tag, member, declared, 0))", "            .any(|(tag, member)| declared(tag, &member.name, &member.ty))"),
    ("view", "struct-is-a-union", AGGREGATE, "if record[\"tagUsed\"].as_str() == Some(\"union\") {\n                        self.unions", "if record[\"tagUsed\"].as_str().is_some() {\n                        self.unions"),
    ("view", "unnamed-member-hides", FLOOR, ".filter(|segment| !segment.name.is_empty())", ".filter(|segment| true || !segment.name.is_empty())"),
]


def run(gap, log):
    text, code = "", 0
    for command in SUITES[gap]:
        done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        text += done.stdout
        code = code or done.returncode
    log.write_text(text)
    return code, "could not compile" not in text, sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    chosen = [row for row in MUTATIONS if not sys.argv[2:] or {row[0], row[1]} & set(sys.argv[2:])]
    for _, name, path, old, _ in chosen:
        assert path.read_text().count(old) == 1, (name, path.read_text().count(old))
    bad = 0
    for gap, name, path, old, new in chosen:
        original = path.read_bytes()
        try:
            path.write_bytes(original.decode().replace(old, new).encode())
            code, built, failed = run(gap, out / f"{name}.log")
        finally:
            path.write_bytes(original)
        caught = built and code != 0 and failed
        bad += not caught
        print(f"{gap} {name}: {'caught' if caught else 'SURVIVED' if built else 'NOT BUILT'} {failed}", flush=True)
    for gap in dict.fromkeys(row[0] for row in chosen):
        code, _, failed = run(gap, out / f"green-{gap}.log")
        bad += code != 0
        print(f"{gap} green: exit {code} {failed}", flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
