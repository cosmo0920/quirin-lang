#!/usr/bin/env python3
"""Card PARENTHESISED-BASE-HIDES-DECLARED-MEMBER-WRITE: remove each new check
in turn and require a control to fail.

Usage: mutations.py OUT_DIR [NAME...]   (worktree root, inside the toolchain env)

Inputs are restored by rewriting their bytes, and a green run follows the last
mutation.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
WRITE = SRC / "declared_member_write.rs"
USERS = SRC / "legacy_counted_users.rs"
CELLS = SRC / "legacy_descriptor_cells.rs"
FLOOR = SRC / "legacy_cell_write_floor.rs"
TRANSFER = SRC / "legacy_transfer.rs"
PLACE = SRC / "grouped_place.rs"
RACE = SRC / "parallel_race.rs"
PATH = SRC / "typed_access_path.rs"
HANDOFF = SRC / "member_handoff.rs"
REGISTER = SRC / "registration_by_id.rs"
MOVE = SRC / "legacy_member_move_out.rs"
LIST = SRC / "legacy_list_iteration.rs"
FAMILY = SRC / "legacy_return_family.rs"

# A body with an unread cell write is `Unknown` already, so no summary of it is
# derived; the unmodeled exit is a second line of defence.
EXPECTED_SURVIVORS = {"floor-exit-modeled"}

MUTATIONS = [
    # The counter's reader.
    ("base-parentheses-unread", WRITE, "[\"(\", inner @ .., \")\"] => group = inner", "[\"(\", inner @ .., \")\"] if false => group = inner"),
    ("place-parentheses-unread", WRITE, "if texts[last] == \")\" {\n        let open = opening(texts, last)?;\n        if is_argument_list", "if texts[last] == \")\" {\n        let open = opening(texts, last)?;\n        if true || is_argument_list"),
    ("unresolved-base-skipped", USERS, "    let place = &texts[write.start..write.end];", "    write.base?;\n    let place = &texts[write.start..write.end];"),
    ("unresolved-base-is-a-step", WRITE, "(true, Some(1)) => Reading::Added", "(_, Some(1)) => Reading::Added"),
    ("a-call-is-a-name", WRITE, "(texts[access] == \"->\" && !called)", "(texts[access] == \"->\" && (true || !called))"),
    ("a-dot-is-an-arrow", WRITE, "(texts[access] == \"->\" && !called)", "((true || texts[access] == \"->\") && !called)"),
    ("prefix-step-is-stable", USERS, "&& write.start == index\n", "&& false && write.start == index\n"),
    ("grouped-zero-check-unread", USERS, "for check in zero_comparisons(texts, &|member| counters.contains(member)) {", "for check in zero_comparisons(texts, &|_| false) {"),
    # Rule 38c's reader and its floor.
    ("cell-base-parentheses-unread", CELLS, "[root] if is_identifier(root) => {", "[root] if is_identifier(root) && base.len() == 1 => {"),
    ("cell-step-unread", CELLS, "matches!(pair, [a, b] if a == b && matches!(a.as_str(), \"+\" | \"-\"))", "matches!(pair, [a, b] if false && a == b && matches!(a.as_str(), \"+\" | \"-\"))"),
    ("unknown-root-store-passes", CELLS, ".store(path, *value, |_| None)\n                {", ".store(path, *value, |_| None)\n                    && false\n                {"),
    ("floor-off", FLOOR, "    cfg.unread_cell_writes = unread_writes;", "    cfg.unread_cell_writes = UnreadCellWrites::new();\n    let _ = unread_writes;"),
    ("floor-ignores-the-step", WRITE, "declared && !(statement && step_recorded)", "declared && !(statement && step_recorded && false)"),
    ("floor-takes-any-statement", WRITE, "declared && !(statement && step_recorded)", "declared && !(statement || step_recorded)"),
    ("floor-comma-line", FLOOR, "statement.and_then(|whole| index.node_line(whole)),", "statement.and_then(|whole| index.node_line(whole)).filter(|_| false),"),
    ("floor-exit-modeled", TRANSFER, "output.unmodeled |= !cfg.unread_cell_writes.is_empty();", "output.unmodeled |= false && !cfg.unread_cell_writes.is_empty();"),
    # The parallel-race extractor.
    ("race-reads-raw-tokens", RACE, "let tokens = crate::grouped_place::ungrouped(tokenize_with_conditionals(source).0);", "let tokens = tokenize_with_conditionals(source).0;"),
    ("drops-an-argument-list", PLACE, "Before::Control | Before::Call => false,", "Before::Control => false,\n        Before::Call => true,"),
    ("drops-an-unselected-name", PLACE, "Content::Name | Content::Pointed => selected,", "Content::Name | Content::Pointed => selected || true,"),
    ("doubled-pair-kept", PLACE, "let doubled = at > 0", "let doubled = false && at > 0"),
    # The may-alias obligation of `(*p).f`.
    ("typed-path-star-dot", PATH, "(first.0 == \"*\" && steps.get(1).is_some_and(|s| s.0 == \".\"))", "(false && first.0 == \"*\" && steps.get(1).is_some_and(|s| s.0 == \".\"))"),
    ("return-family-untracked", FAMILY, "if starred && pointee_member(texts, index) {", "if false && starred && pointee_member(texts, index) {"),
    ("return-family-may-bind", FAMILY, "|| (next != Some(\"[\") && pointee_member(texts, index)) {", "|| (false && next != Some(\"[\") && pointee_member(texts, index)) {"),
    # The interference scans of the census.
    ("handoff-grouped-use", HANDOFF, "None if grouped_member_path(body, index)", "None if false && grouped_member_path(body, index)"),
    ("register-group-is-a-test", REGISTER, "        _ => false,\n    }\n}\n\nconst STORES", "        _ => grouped,\n    }\n}\n\nconst STORES"),
    ("move-out-grouped-address", MOVE, "crate::declared_member_write::base_start(&texts, at).unwrap_or(at)", "at - 1"),
    ("move-out-grouped-write", MOVE, "while groups > 0 && texts.get(after)", "while false && groups > 0 && texts.get(after)"),
    ("list-grouped-link", LIST, "|| (matches!(argument, [\"&\", \"(\", ..])", "|| (false && matches!(argument, [\"&\", \"(\", ..])"),
    ("list-grouped-head", LIST, "left == right || plain(left) == plain(right)", "left == right || (false && plain(left) == plain(right))"),
]


def run(log):
    base = ["cargo", "test", "-p", "qcore-c-gateway"]
    text, code = "", 0
    for command in (base + ["--lib", "--", "--test-threads", "2", "declared_member_write", "grouped_place", "counted_users",
                            "parallel_race", "cell_write_floor", "descriptor_cells", "return_family", "typed_access_path",
                            "member_handoff", "registration_by_id", "member_move_out"],
                    base + ["--test", "declared_member_write", "--test", "adversarial_never_safe",
                            "--test", "descriptor_cell_protocols", "--test", "intrusive_list_iteration", "--no-fail-fast", "--", "--test-threads", "2"]):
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
