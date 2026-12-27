#!/usr/bin/env python3
"""Card MAY-ALIAS-TYPEDEF-RECORD: remove each new check in turn and require a
control to fail.

Usage: mutations.py OUT_DIR [READER|NAME...]   (worktree root, inside the toolchain env)

Each mutation runs the suites of its reader. Inputs are restored by rewriting
their bytes, and a green run of every reader follows the last mutation.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
CLASS = SRC / "record_pointer_class.rs"
ALIAS = SRC / "may_alias.rs"
TYPES = SRC / "typed_field_access.rs"
AGGREGATE = SRC / "aggregate_value.rs"
VIEW = SRC / "void_view.rs"
PATH = SRC / "typed_access_path.rs"

GATEWAY = ["cargo", "test", "-p", "qcore-c-gateway", "--no-fail-fast"]
SUITE = GATEWAY + ["--test", "typedef_record_alias", "--test", "adversarial_never_safe"]
SUITES = {
    "tokens": [GATEWAY + ["--lib", "--", "may_alias", "record_pointer_class"], SUITE],
    "clang": [SUITE],
}

MUTATIONS = [
    # The class of a declared name, read from the tokens.
    ("tokens", "unread-relates-to-nothing", CLASS, "        _ => true,\n    }\n}\n\n/// The records each", "        _ => false,\n    }\n}\n\n/// The records each"),
    ("tokens", "every-record-is-related", CLASS, "=> left == right,", "=> left == right || true,"),
    ("tokens", "unread-has-no-class", CLASS, "=> Some(PointedRecord::Unread),\n            _ => None,", "=> None,\n            _ => None,"),
    ("tokens", "unread-name-is-no-pointer", CLASS, "(Base::Unread, [] | [Level::Pointer])", "(Base::Unread, [Level::Pointer])"),
    ("tokens", "any-depth-is-the-pointer", CLASS, "(Base::Record(key), [Level::Pointer])", "(Base::Record(key), [Level::Pointer, ..])"),
    ("tokens", "undeclared-typedef-is-plain", CLASS, "cloned().unwrap_or(Shape::UNREAD));", "cloned().unwrap_or(Shape { levels: Vec::new(), base: Base::Plain }));"),
    ("tokens", "first-meaning-stays", CLASS, "if *known != shape {", "if false && *known != shape {"),
    ("tokens", "typedef-levels-dropped", CLASS, "levels.extend(base.levels.iter().copied());", ""),
    ("tokens", "one-declarator-read", CLASS, "Some(&\",\") => {}", "Some(&\",\") => at = texts.len(),"),
    ("tokens", "qualifier-ends-the-type", CLASS, "    \"const\",\n    \"volatile\",\n    \"restrict\",", "    \"volatile\",\n    \"restrict\","),
    ("tokens", "attribute-group-unread", CLASS, "                at = past_group(texts, at)?;\n            }\n        } else if NEUTRAL", "                at += 0;\n            }\n        } else if NEUTRAL"),
    ("tokens", "untagged-records-are-one", CLASS, "None => format!(\"{text} at {}\", origin + at),", "None => format!(\"{text} at {}\", (origin + at) * 0),"),
    ("tokens", "a-union-is-no-record", CLASS, "shape = base(if text == \"enum\" {", "shape = base(if text != \"struct\" {"),
    ("tokens", "typeof-is-plain", CLASS, "shape = base(if text == \"_BitInt\" {", "shape = base(if text != \"_Atomic\" {"),
    ("tokens", "atomic-group-is-plain", CLASS, "shape = base(if text == \"_BitInt\" {", "shape = base(if text == \"_BitInt\" || text == \"_Atomic\" {"),
    ("tokens", "array-parameter-is-an-array", CLASS, "                *outer = Level::Pointer;", "                let _ = outer;"),
    ("tokens", "unread-typedef-forgotten", CLASS, "                        types.note(name, Shape::UNREAD);", "                        let _ = name;"),
    ("tokens", "unread-declaration-forgotten", CLASS, "                note(name, PointedRecord::Unread);", "                let _ = name;"),
    ("tokens", "a-product-declares", CLASS, "if position == Position::Local && !self.starts_declaration(texts) {", "if false && position == Position::Local && !self.starts_declaration(texts) {"),
    ("tokens", "parameters-unread", TYPES, "            .declared(group, Position::Parameter, pointed);", "            .declared(&group[..0], Position::Parameter, pointed);"),
    ("tokens", "locals-unread", TYPES, "            .declared(&body[start..end], Position::Local, pointed);", "            .declared(&body[start..start], Position::Local, pointed);"),
    ("tokens", "one-class-of-a-name", ALIAS, "                    && own\n                        .iter()\n", "                    && own\n                        .iter()\n                        .take(1)\n"),
    # The record an expression or a view has, read from Clang's tree.
    ("clang", "typedef-carries-nothing", PATH, "self.aggregates.pointed_record(&cursor[\"type\"]).is_some();", "self.aggregates.pointed_record(&cursor[\"type\"]).is_some() && cursor[\"type\"][\"qualType\"].as_str().is_some_and(|text| text.contains(\"struct \"));"),
    ("clang", "typedef-of-a-typedef", AGGREGATE, "Some(Target::Alias(alias)) => self.alias_record(alias, depth + 1),", "Some(Target::Alias(_)) => None,"),
    ("clang", "qualified-pointee", AGGREGATE, "\"_Atomic\"))\n            .collect::<Vec<_>>();\n        // A record with no tag", "\"_Atomic\") || *word == \"const\")\n            .collect::<Vec<_>>();\n        // A record with no tag"),
    ("clang", "union-pointee", AGGREGATE, "            [\"struct\" | \"union\", _] => Some(match self.named", "            [\"struct\", _] => Some(match self.named"),
    ("clang", "opaque-tag-unread", AGGREGATE, "None => ClangPointee::Record(words.join(\" \")),", "None => ClangPointee::Unread,"),
    ("clang", "two-meanings-are-none", AGGREGATE, "Some(None) => Some(ClangPointee::Unread),", "Some(None) => None,"),
    ("clang", "opaque-typedef-is-none", AGGREGATE, "Some(Target::Record(_)) | None => Some(ClangPointee::Unread),", "Some(Target::Record(_)) | None => None,"),
    ("clang", "view-as-a-typedef", VIEW, "let Some(viewed) = aggregates.record_spelled(key) else {", "let Some(viewed) = aggregates.record_spelled(key).filter(|_| key.starts_with(\"struct \")) else {"),
    ("clang", "view-peer-as-a-typedef", VIEW, "                    other == viewed\n", "                    other == viewed && qual(node).is_some_and(|text| text.contains(\"struct \"))\n"),
    ("clang", "view-peer-unread", VIEW, "                        || other == ClangPointee::Unread\n", ""),
    ("clang", "every-view-refused", VIEW, "                    other == viewed\n", "                    true || other == viewed\n"),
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
