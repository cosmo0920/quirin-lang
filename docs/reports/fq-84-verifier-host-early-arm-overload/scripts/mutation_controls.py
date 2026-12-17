#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Positive controls for the early-arm guard of
closed_input_does_not_mask_descendant_timeout_or_accept_a_partial_request.

Each mutation rewrites crates/qcore-verifier-host/src/lib.rs, builds the
`standalone_host` test binary through gate_slot's build lane, runs the arm, and
restores the original bytes (asserted by SHA-256). A mutation is *killed* when
the arm fails. Usage, from the worktree root, under private/toolchain/env.sh:

    python3 docs/reports/fq-84-verifier-host-early-arm-overload/scripts/mutation_controls.py <log-dir>
"""
import hashlib, pathlib, subprocess, sys

SRC = pathlib.Path("crates/qcore-verifier-host/src/lib.rs")
MUTATIONS = {
    # A host 500 ms late at its deadline. At ambient load the encoded-request
    # overhead is ~105 ms, so the retired one-second guard passed this.
    "late-at-deadline": (
        "                return Err(ProviderFailure::Timeout);\n",
        "                std::thread::sleep(Duration::from_millis(500));\n"
        "                return Err(ProviderFailure::Timeout);\n",
    ),
    # A host whose deadline fires at a quarter of the declared budget.
    "early-deadline": (
        ".checked_add(Duration::from_millis(enforced.wall_clock_ms))",
        ".checked_add(Duration::from_millis(enforced.wall_clock_ms / 4))",
    ),
}


def run(cmd, log):
    with open(log, "w") as out:
        return subprocess.run(cmd, stdout=out, stderr=subprocess.STDOUT).returncode


def main():
    logs = pathlib.Path(sys.argv[1])
    logs.mkdir(parents=True, exist_ok=True)
    original = SRC.read_bytes()
    digest = hashlib.sha256(original).hexdigest()
    link = subprocess.run(
        ["python3", "scripts/test_link_config.py"], capture_output=True, text=True, check=True
    ).stdout.split()
    results = {}
    try:
        for name, (old, new) in MUTATIONS.items():
            text = original.decode()
            assert text.count(old) == 1, name
            SRC.write_bytes(text.replace(old, new).encode())
            build = run(
                ["python3", "scripts/gate_slot.py", "build", "--", "cargo", "test", *link,
                 "-p", "qcore-verifier-host", "--test", "standalone_host", "--no-run"],
                logs / f"{name}.build.log",
            )
            if build != 0:
                results[name] = f"build failed ({build})"
                continue
            test = run(
                ["cargo", "test", *link, "-p", "qcore-verifier-host", "--test",
                 "standalone_host", "--", "closed_input"],
                logs / f"{name}.test.log",
            )
            results[name] = "killed" if test != 0 else "SURVIVED"
    finally:
        SRC.write_bytes(original)
        assert hashlib.sha256(SRC.read_bytes()).hexdigest() == digest
    for name, outcome in results.items():
        print(f"{name}: {outcome}")
    return 0 if all(v == "killed" for v in results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
