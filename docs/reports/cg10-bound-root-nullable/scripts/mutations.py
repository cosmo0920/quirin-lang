#!/usr/bin/env python3
"""Remove each check of rule 77a in turn; its control or vector must fail.

usage: mutations.py [--check | --count | --only N]

Run each `--only N` through its own `scripts/gate_slot.py build` job: the source
is changed only while that job holds its slot, and no job is long.
"""
import subprocess
import sys

D = "crates/qcore-c-gateway/src/untracked_null_test.rs"
A = "crates/qcore-c-gateway/src/legacy_untracked_null_test.rs"
G = "crates/qcore-c-gateway/src/legacy_borrowed_path_local.rs"
MUTATIONS = [
    ("decide: eligibility", D, "if !facts.eligible {", "if false {"),
    ("decide: target-free", D, "} else if !facts.target_free {", "} else if false {"),
    ("decide: rooted place", D, "} else if facts.rooted {", "} else if false {"),
    ("decide: path refused", D, "} else if facts.path_refused {", "} else if false {"),
    ("decide: tracks", D, "} else if facts.tracks {", "} else if false {"),
    ("facts: eligibility", A, "eligible: eligible.contains(name),", "eligible: { let _ = eligible; true },"),
    ("facts: rule 11d root", A, "crate::bound_untracked_store_address::eligible_root_by_name(&index.function, name)", "crate::bound_untracked_store_address::eligible_root_by_name(&index.function, name) || true"),
    ("facts: a formal", A, "&& !self.formal_parameters.contains(*name)", ""),
    ("facts: path refused", A, "path_refused: state.unmodeled,", "path_refused: false,"),
    ("facts: tracks", A, "tracks: tracks(state),", "tracks: tracks(state) && false,"),
    ("hook: off", G, "|| super::untracked_null_test_route::decides(", "|| false && super::untracked_null_test_route::decides("),
]
if "--count" in sys.argv:
    print(len(MUTATIONS))
    sys.exit(0)
if "--only" in sys.argv:
    MUTATIONS = [MUTATIONS[int(sys.argv[sys.argv.index("--only") + 1])]]
missed = 0
for name, path, old, new in MUTATIONS:
    with open(path, encoding="utf-8") as handle:
        source = handle.read()
    assert source.count(old) == 1, (name, source.count(old))
    if "--check" in sys.argv:
        continue
    try:
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(source.replace(old, new))
        lines = []
        for target in (["--test", "untracked_null_test"], ["--lib", "--", "untracked_null_test"]):
            run = subprocess.run(["cargo", "test", "-p", "qcore-c-gateway", *target],
                                 capture_output=True, text=True, check=False)
            lines += (run.stdout + run.stderr).splitlines()
        failed = sorted({line.split()[1] for line in lines if line.startswith("test ") and line.endswith("FAILED")})
        errors = [line for line in lines if line.startswith("error[")]
        missed += not failed
        print("CAUGHT" if failed else "MISSED", "-", name, "-", ", ".join(failed), errors[:1] or "", flush=True)
    finally:
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(source)
sys.exit(1 if missed else 0)
