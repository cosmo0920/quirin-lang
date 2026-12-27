#!/usr/bin/env python3
"""Card CONF-GATEWAY-FILE-TRANSPORT-COPY-FRONTEND: remove each check of the
copy transport in turn and require a control to fail.

Usage: mutations.py OUT_DIR [NAME...]   (worktree root, inside the toolchain env)

A green baseline is required first, inputs are restored by rewriting their
bytes, and a green run follows the last mutation. A mutation counts as caught only when the crate built and a named
test failed.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
COPY = SRC / "legacy_frontend_copy.rs"
DECIDE = SRC / "legacy_source_location.rs"
AST = SRC / "typed_c_ast.rs"
PREPARATION = SRC / "legacy_preparation.rs"
LEGACY = SRC / "legacy_c.rs"
PROJECTION = pathlib.Path("crates/qcore-audit/src/projection.rs")

GATEWAY = [["cargo", "test", "-p", "qcore-c-gateway", "--lib", "--", "--test-threads", "2",
            "source_location", "frontend_copy"]]
AUDIT = [["cargo", "test", "-p", "qcore-audit", "--test", "source_location_views", "--",
          "--test-threads", "2"]]

ELSEWHERE = "if !facts.all_presumed_main {\n                if facts.one_presumed_file && facts.copy_transportable {"
DIRECTORY = "answered with the portable last component instead.\n                if facts.one_presumed_file && facts.copy_transportable {"

MUTATIONS = [
    # The admission.
    ("two-files-elsewhere", GATEWAY, DECIDE, ELSEWHERE, ELSEWHERE.replace("facts.one_presumed_file && ", "")),
    ("untransportable-elsewhere", GATEWAY, DECIDE, ELSEWHERE, ELSEWHERE.replace(" && facts.copy_transportable", "")),
    ("untransportable-directory", GATEWAY, DECIDE, DIRECTORY, DIRECTORY.replace(" && facts.copy_transportable", "")),
    ("first-occurrence-only", GATEWAY, DECIDE, ".all(|occurrence| occurrence.presumed.as_deref() == Some(presumed))",
     ".all(|_| true)"),
    ("guessed-escape", GATEWAY, DECIDE, ".filter(|next| matches!(next, '\\\\' | '\"'))?", "?"),
    # The binding.
    ("digest-ignored", GATEWAY, COPY, "digests[index].1 == admission.sha256", "!digests[index].1.is_empty()"),
    ("mismatch-reads-stdin", GATEWAY, COPY, "[] if copied_input =>", "[] if copied_input && text.is_empty() =>"),
    ("appended-occurrence", GATEWAY, COPY, "if text[longest..].contains(FILE)", "if text[text.len()..].contains(FILE)"),
    ("two-answers-one-identity", GATEWAY, COPY, "return if known.transport == transport {", "return if known.bytes == text.len() {"),
    ("ambiguous-anonymous", GATEWAY, COPY, "if !found.contains(&&admission.transport) {", "if found.is_empty() {"),
    ("copy-digest-unread", GATEWAY, COPY, "if qcore_schemas::sha256_hex(&bytes) == sha256 {", "if !sha256.is_empty() || bytes.is_empty() {"),
    ("identity-omits-presumed", GATEWAY, COPY, "Ok(Some(presumed)) => format!(\"\\nqcore.presumed-copy.v1:{presumed}\").into_bytes(),",
     "Ok(Some(_)) => Vec::new(),"),
    # The private directory.
    ("climb-uncounted", GATEWAY, COPY, "Step::Up => above + 1,", "Step::Up => above,"),
    ("climb-unguarded", GATEWAY, COPY, "Step::Up => above + 1,", "Step::Up => above,",
     COPY, "if !directory.starts_with(&root.0) {", "if directory.as_os_str().is_empty() {"),
    ("absolute-written", GATEWAY, COPY, "let file = root.0.join(\"copy.c\");", "let file = root.0.join(presumed);"),
    ("no-remap", GATEWAY, COPY, "if self.absolute {", "if self.absolute && self.presumed.is_empty() {"),
    ("existing-directory-reused", GATEWAY, COPY, "match builder.create(&path) {", "match builder.recursive(true).create(&path) {"),
    ("not-removed", GATEWAY, COPY, "let _ = std::fs::remove_dir_all(&self.0);", "let _ = &self.0;"),
    ("shared-name", GATEWAY, COPY, "NEXT.fetch_add(1, Ordering::Relaxed)", "NEXT.load(Ordering::Relaxed) / 1_000_000",
     COPY, "Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}",
     "Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Ok(Self(path)),"),
    ("option-operand", GATEWAY, COPY, "|| presumed.starts_with('-')", "|| presumed.starts_with(\"--\")"),
    ("absent-absolute", GATEWAY, COPY, "Some(Placement::Absolute) => Path::new(presumed).is_file(),", "Some(Placement::Absolute) => true,"),
    # The launches.
    ("layout-copy-dropped-early", GATEWAY, AST,
     "            \"-fdump-record-layouts-complete\",\n        ])\n        .args(extra.iter().flat_map(|flag| [\"-Xclang\", flag]));\n    frontend.append_operand(&mut command);\n",
     "            \"-fdump-record-layouts-complete\",\n        ])\n        .args(extra.iter().flat_map(|flag| [\"-Xclang\", flag]));\n    frontend.append_operand(&mut command);\n    drop(frontend);\n    let frontend = unit.append_frontend_text(&mut std::process::Command::new(\"unused\"), source)?;\n"),
    ("rebuilt-unit-anonymous", GATEWAY, PREPARATION, ".is_some_and(|text| text.contains(\"__builtin_FILE\"))", ".is_some_and(|text| text.is_empty())"),
    ("bounds-view-anonymous", AUDIT, PROJECTION,
     "            // Rule 11ab: a FILE builtin is answered as admitted.\n            input: prepared.frontend_input(),\n            ..Default::default()\n        };\n        record_bounds(",
     "            ..Default::default()\n        };\n        record_bounds("),
    ("data-only-view-anonymous", AUDIT, PROJECTION,
     "                // Rule 11ab: a FILE builtin is answered as admitted.\n                input: prepared.frontend_input(),\n", ""),
]


def run(commands, log):
    text, code = "", 0
    for command in commands:
        done = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        text += done.stdout
        code = code or done.returncode
    log.write_text("\n".join(line[:400] for line in text.splitlines()) + "\n")
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", text, re.M)))
    return code, "could not compile" not in text, failed


def main():
    out = pathlib.Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    # A red baseline would make every mutation look caught.
    code, _, failed = run(GATEWAY + AUDIT, out / "baseline.log")
    print(f"baseline: exit {code} {failed}", flush=True)
    if code:
        return 1
    survived = 0
    for name, tests, *edits in MUTATIONS:
        if sys.argv[2:] and name not in sys.argv[2:]:
            continue
        originals = {}
        try:
            for path, old, new in zip(*[iter(edits)] * 3):
                originals.setdefault(path, path.read_bytes())
                text = path.read_bytes().decode()
                assert text.count(old) == 1, (name, old, text.count(old))
                path.write_bytes(text.replace(old, new).encode())
            code, built, failed = run(tests, out / f"{name}.log")
        finally:
            for path, original in originals.items():
                path.write_bytes(original)
                assert path.read_bytes() == original
        caught = built and code != 0 and failed
        survived += not caught
        names = ", ".join(test.rsplit("::", 1)[-1] for test in failed)
        print(f"{name}: {'caught' if caught else 'SURVIVED' if built else 'NOT BUILT'}: {names}", flush=True)
    code, _, failed = run(GATEWAY + AUDIT, out / "green.log")
    print(f"green: exit {code} {failed}")
    return 1 if survived or code else 0


if __name__ == "__main__":
    sys.exit(main())
