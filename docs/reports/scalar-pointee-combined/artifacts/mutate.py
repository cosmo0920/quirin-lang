#!/usr/bin/env python3
"""Weaken one check at a time and name the tests that fail.

Run from the root of a worktree of its own, under private/toolchain/env.sh:
    python3 docs/reports/scalar-pointee-combined/artifacts/mutate.py OUT [NAME...]
Each file is written back byte for byte after its mutation.
"""

import pathlib
import re
import subprocess
import sys

SRC = pathlib.Path("crates/qcore-c-gateway/src")
OWNED, PAIR, READS = "legacy_owned_members.rs", "legacy_scalar_pair.rs", "legacy_source_record_reads.rs"
TRANSFER, ALIAS, CLASS = "legacy_transfer.rs", "may_alias.rs", "record_pointer_class.rs"
INDEXED = "indexed_collection.rs"

# name, file, text, replacement
MUTATIONS = [
    # The relation.
    ("a-record-pair-is-a-scalar-one", CLASS, "            .any(|class| matches!(class, Scalar(_) | Character))", "            .any(|_| true)"),
    ("an-unread-pair-is-a-scalar-one", CLASS, "        && ![one, other].contains(&&Unread)\n", ""),
    ("a-scalar-pair-is-forgotten", READS, "            pair = Some(Pair::Scalar);", "            pair = None;"),
    ("a-typed-peer-is-a-scalar", ALIAS, "related(one, other) && !scalar_pair(one, other)", "related(one, other)"),
    ("no-inequality-of-scalars", ALIAS, "        self.any_pair(one, other, related)", "        self.any_pair(one, other, |a, b| related(a, b) && !scalar_pair(a, b))"),
    # live
    ("live-of-a-callers-object", PAIR, "own: super::is_new_site(not_new, *site),", "own: true,"),
    ("live-of-a-dead-object", PAIR, "live: state.resources.get(site) == Some(&LIVE)\n                    && !state.unresolved_effect_sites.contains(site),", "live: true,"),
    ("live-of-an-unresolved-object", PAIR, "live: state.resources.get(site) == Some(&LIVE)\n                    && !state.unresolved_effect_sites.contains(site),", "live: state.resources.get(site) == Some(&LIVE),"),
    ("live-needs-one-target", PAIR, "targets.all(|target| target.own && target.live)", "targets.any(|target| target.own && target.live)"),
    ("live-of-an-unknown-pointer", PAIR, "    known && targets.peek()", "    let _ = known;\n    targets.peek()"),
    ("live-of-nothing", PAIR, "known && targets.peek().is_some() && ", "known && "),
    ("an-element-that-took-an-argument-is-new", PAIR, "sites.all(|&site| super::is_new_site(not_new, site))", "sites.all(|_| true)"),
    ("a-released-element-is-live", INDEXED, "            Slot::Unfilled | Slot::Released { .. } => None,\n        }\n        .map(|sites|", "            Slot::Unfilled | Slot::Released { .. } => Some(None),\n        }\n        .map(|sites|"),
    ("no-live-discharge", READS, "if read.scalar && super::scalar_pair_route::is_live(state, not_new, read) {", "if false {"),
    ("live-for-records-too", READS, "if read.scalar && super::scalar_pair_route::is_live(state, not_new, read) {", "if super::scalar_pair_route::is_live(state, not_new, read) {"),
    # older, uncaptured
    ("older-with-any-write", PAIR, "(parameter || !writes.is_empty()) && only(writes, Written::Declared)", "parameter || !writes.is_empty()"),
    ("acquired-with-any-write", PAIR, "!parameter && !writes.is_empty() && only(writes, Written::Acquired)", "!parameter && !writes.is_empty()"),
    ("acquired-of-a-parameter", PAIR, "!parameter && !writes.is_empty() && only(writes, Written::Acquired)", "!writes.is_empty() && only(writes, Written::Acquired)"),
    ("older-with-its-address-taken", PAIR, "            if uses.address {\n                continue;\n            }\n", ""),
    ("a-static-name-is-automatic", PAIR, "uses.declarations != 1 || uses.ids.len() != 1 || uses.outside", "uses.declarations != 1 || uses.ids.len() != 1"),
    ("two-objects-of-one-name", PAIR, "uses.declarations != 1 || uses.ids.len() != 1 || uses.outside", "uses.outside"),
    ("no-older-discharge", PAIR, "        older || uncaptured\n", "        let _ = older;\n        uncaptured\n"),
    ("no-uncaptured-discharge", PAIR, "        older || uncaptured\n", "        let _ = uncaptured;\n        older\n"),
    ("a-read-through-the-name-counts", PAIR, ".is_some_and(|root| !mentions.contains(root));", ".is_some_and(|_| true);"),
    ("a-copy-is-no-capture", PAIR, "self.uses.entry(name).or_default().captured = true;", "self.uses.entry(name).or_default().captured = false;"),
    ("an-address-is-no-capture", PAIR, "self.uses.entry(name).or_default().located = true;", "let _ = name;"),
    ("a-retaining-call-lends", PAIR, "    if plain != ResourceFunctionContract::new(contract.parameters.clone(), contract.result) {\n        return None;\n    }\n", ""),
    ("are-two-for-records-too", READS, "                Some(Pair::Records) => records.push(name.clone()),", "                Some(Pair::Records) if objects.are_two(read.name(), &read.mentions, name) => {}\n                Some(Pair::Records) => records.push(name.clone()),"),
    # A call that takes an argument over.
    ("nothing-is-taken-over", ALIAS, "    !matches!(\n        mode,\n        ResourceParameterMode::Borrowed", "    false && !matches!(\n        mode,\n        ResourceParameterMode::Borrowed"),
    ("a-conditional-hand-on-takes-nothing", ALIAS, "        .chain(\n            contract\n                .ptr_nullness_handoffs\n                .iter()\n                .map(|one| one.param_index),\n        )\n", ""),
    ("an-adopted-result-acquires", PAIR, "                    .all(|mode| *mode == ResourceParameterMode::Borrowed)\n                && crate::may_alias::taken_positions(contract).is_empty()", "                    .all(|_| true)"),
    ("an-adopted-result-is-fresh", TRANSFER, "            && taken_over(instruction).is_none() =>", "            =>"),
    ("an-adopted-site-is-new", TRANSFER, "            .chain(adopted_sites(&cfg, &alias))\n", ""),
    ("no-adoption-is-new", TRANSFER, "        out.fresh_tainted.extend(adopted);\n", "        let _ = adopted;\n"),
    ("a-taken-name-is-another", ALIAS, "        tainted.insert(one.to_owned());\n", ""),
    ("what-is-tainted-by-a-taken-name-is-another", ALIAS, "        tainted.extend(fresh_tainted.get(one)?.iter().cloned());", "        fresh_tainted.get(one)?;"),
    ("an-adopted-local-of-a-callee-is-fresh", READS, "            && crate::may_alias::taken_positions(c).is_empty()\n", ""),
    # The premise.
    ("no-premise", READS, "Some(Pair::Scalar) if walk.apart_by_ownership(cfg, &owned, read, name) => {", "Some(Pair::Scalar) if false && walk.apart_by_ownership(cfg, &owned, read, name) => {"),
    ("the-premise-is-not-listed", READS, "                premise.set(true);\n", ""),
    ("a-caller-does-not-list-the-premise", TRANSFER, "        crate::arm_obligations::carry_declaration_premise(\n            &cfg.function,\n            super::owned_members::RULE,\n            super::owned_members::PREMISE,\n        );\n", ""),
    ("the-premise-tells-two-records-apart", OWNED, "released.root == self.root && !self.at_or_under(released)", "!self.at_or_under(released)"),
    ("the-premise-tells-a-member-from-itself", OWNED, " && !self.at_or_under(released)", ""),
    ("a-union-member-is-its-own-place", OWNED, "            .any(|step| step.member.is_empty() || aggregates.in_a_union(&step.field))", "            .any(|step| step.member.is_empty() && aggregates.in_a_union(&step.field))"),
    ("any-name-is-steady", OWNED, "                        && root.contains(&path.root)\n", "                        && (root.contains(&path.root) || true)\n"),
    ("a-name-whose-address-is-taken-is-steady", OWNED, "                        &self.objects.steady\n", "                        &self.objects.single\n"),
    ("a-store-before-the-release-is-forgotten", OWNED, "!(before_release || before_read || rebound)", "!((before_release && false) || before_read || rebound)"),
    ("a-store-before-the-read-is-forgotten", OWNED, "!(before_release || before_read || rebound)", "!(before_release || (before_read && false) || rebound)"),
    ("a-name-bound-again-is-forgotten", OWNED, "!(before_release || before_read || rebound)", "!(before_release || before_read || (rebound && false))"),
    ("a-store-of-any-pointer-keeps-it", OWNED, "    matches!(written(value, contracts), Written::Null | Written::Acquired)", "    let _ = written(value, contracts);\n    true"),
    ("a-store-through-a-pointer-is-forgotten", OWNED, "            _ => Target::Any,\n        };\n        self.add(node, target);", "            _ => return,\n        };\n        self.add(node, target);"),
    ("the-address-of-a-member-is-forgotten", OWNED, "                            if is_pointer(plain(place)) && kind(plain(place)) != \"DeclRefExpr\" =>", "                            if false && is_pointer(plain(place)) =>"),
    ("a-callees-writes-are-forgotten", OWNED, "    for (name, lines, span) in &read.calls {", "    for (name, lines, span) in read.calls.iter().take(0) {"),
    ("the-callees-of-a-callee-are-forgotten", OWNED, "        work.extend(calls.iter().cloned());\n", "        let _ = calls;\n"),
    ("an-initializer-shares-nothing", OWNED, "                if !kept && let Some(name)", "                if false && !kept && let Some(name)"),
    ("a-number-may-be-a-pointer", OWNED, "    is_arithmetic(type_of(node)) || !aggregates.class_of(node).may_hold_identity()", "    let _ = aggregates;\n    is_arithmetic(type_of(node))"),
    ("a-callee-broke-nothing-before-its-release", OWNED, "            .all(|write| !read.again && (write.span.0 >= end || write.call == Some(start)))", "            .all(|write| !read.again && (write.span.0 >= end || write.call == Some(start)) || true)"),
    ("a-callees-formal-is-never-bound-again", OWNED, "objects.steady.contains(name) && !read.writes.iter().any(written)", "{\n                        let _ = written;\n                        objects.steady.contains(name)\n                    }"),
    # A record the callee made.
    ("own-members-are-the-callers", READS, "        if !records.iter().all(ClangPointee::may_be_record)\n            && self", "        if false\n            && self"),
    ("a-record-kept-has-own-members", OWNED, "        if !releases_record || !step.arrow {", "        if !step.arrow {"),
    ("a-member-copied-out-is-own", OWNED, "            && !objects.members_out.contains(root)\n", ""),
    ("a-member-not-filled-is-own", OWNED, "            && read.filled.contains(&step.member)\n", ""),
    ("a-callees-path-is-the-callers", READS, "                                path.at(|at| call.arguments.get(at)?.operand.clone())", "                                path.at(|_| call.arguments.first()?.operand.clone())"),
]


def main() -> int:
    out = pathlib.Path(sys.argv[1])
    chosen = set(sys.argv[2:])
    flags = subprocess.run([sys.executable, "scripts/test_link_config.py"], capture_output=True, text=True, check=True).stdout.split()
    test = ["cargo", "test", *flags, "-p", "qcore-c-gateway", "--no-fail-fast"]
    runs = [test + ["--lib", "--", "may_alias::", "indexed_collection::"], test + ["--test", "scalar_pointee_alias"]]
    survivors = 0
    for name, file, old, new in [("green (no mutation)", CLASS, "", ""), *MUTATIONS]:
        if chosen and name not in chosen:
            continue
        path = SRC / file
        original = path.read_bytes()
        text = original.decode()
        if old and text.count(old) != 1:
            raise SystemExit(f"{name}: {text.count(old)} matches")
        try:
            path.write_bytes(text.replace(old, new).encode() if old else original)
            output = ""
            for run in runs:
                done = subprocess.run(run, capture_output=True, text=True)
                output += done.stdout + done.stderr
        finally:
            path.write_bytes(original)
        if "could not compile" in output:
            result = "DOES NOT COMPILE"
        else:
            failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", output, re.M)))
            result = f"caught {failed}" if failed else "SURVIVES"
        if result == "SURVIVES" and old:
            survivors += 1
        with out.open("a") as log:
            log.write(f"{name}: {result if old or result != 'SURVIVES' else 'every test passes'}\n")
    return survivors != 0


sys.exit(main())
