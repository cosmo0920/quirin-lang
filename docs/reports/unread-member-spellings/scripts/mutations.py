#!/usr/bin/env python3
"""Card UNREAD-MEMBER-SPELLINGS: remove each new check in turn and require a
control to fail.

Usage: mutations.py OUT_DIR [GAP|NAME...]   (worktree root, inside the toolchain env)

Each mutation runs the suites of its gap. Inputs are restored by rewriting
their bytes, and a green run of every gap follows the last mutation.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
WRITE = SRC / "declared_member_write.rs"
ADDRESS = SRC / "legacy_declared_member_address.rs"
USERS = SRC / "legacy_counted_users.rs"
FLOOR = SRC / "legacy_cell_write_floor.rs"
AGGREGATE = SRC / "aggregate_value.rs"
ALIAS = SRC / "may_alias.rs"
PATH = SRC / "typed_access_path.rs"
FAMILY = SRC / "legacy_return_family.rs"
RACE = SRC / "parallel_race.rs"
CORE = pathlib.Path("crates/qcore-core/src/parallel_race.rs")
SUMMARY = SRC / "legacy_summary.rs"
LOOP = SRC / "loop_lifetime_source.rs"
PLACE = SRC / "grouped_place.rs"
CENSUS = SRC / "condvar_census.rs"

GATEWAY = ["cargo", "test", "-p", "qcore-c-gateway", "--no-fail-fast"]
SUITES = {
    "address": [GATEWAY + ["--lib", "--", "declared_member", "aggregate_value", "counted_users", "cell_write_floor"],
                GATEWAY + ["--test", "unread_member_spellings", "--test", "declared_member_write"]],
    "alias": [GATEWAY + ["--lib", "--", "may_alias", "typed_access_path", "return_family"],
              GATEWAY + ["--test", "unread_member_spellings", "--test", "adversarial_never_safe"]],
    "race": [GATEWAY + ["--lib", "--", "parallel_race"],
             ["cargo", "test", "-p", "qcore-core", "--lib", "--", "parallel_race"]],
    "body": [GATEWAY + ["--lib", "--", "grouped_place", "the_plain_reading"],
             GATEWAY + ["--test", "loader_abi_modes", "--test", "loop_lifetime_s3", "--test", "parenthesised_member_write"]],
    "census": [GATEWAY + ["--lib", "--", "grouped_place", "condvar"],
               ["cargo", "test", "-p", "quirin-source-analysis", "--no-fail-fast", "--test", "condvar_join_census",
                "--test", "condvar_path_budgets"]],
}

MUTATIONS = [
    # 1 and 2: the member's address and the whole record.
    ("address", "kept-address-passes", WRITE, "        AddressUse::Kept => true,", "        AddressUse::Kept => false,"),
    ("address", "element-always-read", WRITE, "AddressUse::Element => !elements,", "AddressUse::Element => false,"),
    ("address", "decay-unread", ADDRESS, "Some(\"ArrayToPointerDecay\")", "Some(\"NoSuchDecay\")"),
    ("address", "defined-callee-is-declared", ADDRESS, "    !defined && declared_parameters", "    (true || !defined) && declared_parameters"),
    ("address", "position-unchecked", ADDRESS, "is_some_and(|count| position < count)", "is_some_and(|count| true || position < count)"),
    ("address", "cast-then-dereferenced", ADDRESS, "if used == AddressUse::DeclaredActual => {", "if used != AddressUse::Kept => {"),
    ("address", "sum-is-the-member", ADDRESS, "AddressUse::Dereferenced => AddressUse::Element,", "AddressUse::Dereferenced => AddressUse::Dereferenced,"),
    ("address", "cell-address-off", FLOOR, "&|place| protocol_address(place, &specs),", "&|place| protocol_address(place, &specs).filter(|_| false),"),
    ("address", "cell-address-index", FLOOR, "            segment.index = Index::Any;", "            let _ = Index::Any;"),
    ("address", "cell-whole-record-off", FLOOR, "protocol_write(place, &specs).or_else(|| whole_record(&index, place, &specs))", "protocol_write(place, &specs).or_else(|| whole_record(&index, place, &specs).filter(|_| false))"),
    ("address", "counter-whole-record-off", USERS, "let overwritten = counters_overwritten(&index, &counter);", "let mut overwritten = counters_overwritten(&index, &counter);\n            overwritten.clear();"),
    ("address", "exits-keep-their-count", USERS, "exit.state.undecide_all(what);", "let _ = (&exit, what);"),
    ("address", "callee-writes-hidden", USERS, "            .unnamed_writes(callee)\n            .first()", "            .unnamed_writes(callee)\n            .first()\n            .filter(|_| false)"),
    ("address", "unread-record-is-plain", AGGREGATE, "Stored::Unread => true,", "Stored::Unread => false,"),
    ("address", "embedded-record-skipped", AGGREGATE, "Some(inline) => self.record_reaches(inline, declared, depth + 1),\n                    None => self.type_reaches(&member.ty, declared, depth + 1),", "Some(_) => false,\n                    None => false,"),
    # 3: the may-alias obligation.
    ("alias", "element-carries-nothing", ALIAS, "\"*\" | \"[]\" => record_pointer,", "\"*\" => record_pointer,"),
    ("alias", "scalar-pointer-carries", ALIAS, "\"*\" | \"[]\" => record_pointer,", "\"*\" | \"[]\" => record_pointer || true,"),
    ("alias", "typed-path-element", PATH, "carries_obligation(first.0, record_pointer)", "carries_obligation(first.0, record_pointer && first.0 != \"[]\")"),
    ("alias", "family-element", FAMILY, ".filter(|base| !read.arrow_roots.contains(base)),", ".filter(|base| false && !read.arrow_roots.contains(base)),"),
    # 4: the race report.
    ("race", "unread-base-unrecorded", RACE, "if let Some((field, after)) = selected_member(tokens, i)\n", "if false && let Some((field, after)) = selected_member(tokens, i)\n"),
    ("race", "call-base-is-private", RACE, "may_be_shared: calls || roots", "may_be_shared: roots"),
    ("race", "address-is-an-access", RACE, "&& !is_address_operand(tokens, start)", "&& (true || !is_address_operand(tokens, start))"),
    ("race", "unknown-type-filtered", RACE, "            if untyped {\n", "            if false && untyped {\n"),
    ("race", "worker-entry-passes", CORE, "UnreadPosition::WorkerEntry => may_be_shared,", "UnreadPosition::WorkerEntry => false && may_be_shared,"),
    ("race", "helper-passes", CORE, "checked } => may_be_shared && checked,", "checked } => may_be_shared && checked && false,"),
    ("race", "helper-unchecked", CORE, "checked } => may_be_shared && checked,", "checked } => may_be_shared && (checked || true),"),
    ("race", "master-passes", CORE, "UnreadPosition::Master => after_spawn_before_join,", "UnreadPosition::Master => after_spawn_before_join && false,"),
    ("race", "helper-type-ignored", CORE, "let reaches_context = unread.owner_types.is_empty()", "let reaches_context = true || unread.owner_types.is_empty()"),
    # 5: the body behind a declaration.
    ("body", "plain-body-unread", SUMMARY, "        derive(plain)\n", "        derive(plain).filter(|_| false)\n"),
    ("body", "pass-caches-kept", SUMMARY, "let _caches = crate::legacy_c::OtherStream::open();", ""),
    ("body", "lifetime-star-dot", LOOP, "&& object[\"opcode\"].as_str() == Some(\"*\")", "&& object[\"opcode\"].as_str() == Some(\"none\")"),
    ("body", "possible-call-dropped", PLACE, "if keep_calls && after_grouped_name(&tokens, at)", "if false && keep_calls && after_grouped_name(&tokens, at)"),
    # 6: the census.
    ("census", "census-reads-raw-tokens", CENSUS, "crate::grouped_place::ungrouped_with_indices(raw);", "{\n            let end = raw.len();\n            (raw, (0..=end).collect::<Vec<usize>>())\n        };"),
    ("census", "marks-not-mapped", CENSUS, "                .get(raw_index)\n                .and_then(|index| map.get(*index))", "                .get(raw_index)\n                .and_then(|_| map.get(raw_index))"),
    ("census", "index-off-by-one", PLACE, "partition_point(|origin| *origin < index)", "partition_point(|origin| *origin <= index)"),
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
    bad, gaps = 0, []
    for gap, name, path, old, new in MUTATIONS:
        if sys.argv[2:] and not {name, gap} & set(sys.argv[2:]):
            continue
        if gap not in gaps:
            gaps.append(gap)
        original = path.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, (name, text.count(old))
        try:
            path.write_bytes(text.replace(old, new).encode())
            code, built, failed = run(gap, out / f"{name}.log")
        finally:
            path.write_bytes(original)
            assert path.read_bytes() == original
        caught = built and code != 0 and failed
        bad += not caught
        print(f"{gap} {name}: {'caught' if caught else 'SURVIVED' if built else 'NOT BUILT'} {failed}", flush=True)
    for gap in gaps:
        code, _, failed = run(gap, out / f"green-{gap}.log")
        bad += code != 0
        print(f"{gap} green: exit {code} {failed}", flush=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
