#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card FQ-59 mutation controls for the proof-leg liveness check.

Each control rewrites compiler/tests/ct07_proof_leg.rs in place, runs
`ct_corpus`'s `proof_gated_cases_name_a_live_test_that_reads_the_cases_own_fixture`,
expects it to FAIL with the named refusal, restores the original bytes and
asserts the round trip.  A final baseline run on the restored file must pass.

Run from the repository root, through the toolchain env and a gate_slot build
lane, e.g.:

    sh <abs>/private/toolchain/env.sh python3 scripts/gate_slot.py build -- \
        python3 docs/reports/fq-59-proof-gated-liveness-check-file-scoped/mutation_controls.py \
        --log-dir private/fq59-mutations
"""

import argparse
import pathlib
import subprocess
import sys

TARGET = pathlib.Path("compiler/tests/ct07_proof_leg.rs")
TEST = "proof_gated_cases_name_a_live_test_that_reads_the_cases_own_fixture"
SIGNATURE = "#[test]\nfn ct07_artifact_is_the_lean_proved_disjoint_halves_shape() {\n"
USE = '    let artifact = artifact_of("case.qr", CT07_SOURCE);\n'

# (name, old, new, refusal text the failure must carry)
CONTROLS = [
    (
        # Gap (a): the file still reads CT07's fixture (CT07_SOURCE stays
        # defined and is used by the sibling mutation tests), but the named
        # test no longer does.
        "include-str-moved-out-of-named-test",
        USE,
        '    let artifact = artifact_of("case.qr", include_str!("fixtures/ct/CT01/case.qr"));\n',
        "does not reach `include_str!(\"fixtures/ct/CT07/case.qr\")`",
    ),
    (
        # Gap (b): a cfg that compiles the leg out on every host.
        "cfg-any-on-named-test",
        SIGNATURE,
        "#[test]\n#[cfg(any())]\nfn ct07_artifact_is_the_lean_proved_disjoint_halves_shape() {\n",
        "carries `#[cfg(any())]`",
    ),
    (
        # Gap (b): a host scope the case's proof record does not state.
        "cfg-target-os-on-named-test",
        SIGNATURE,
        '#[cfg(target_os = "linux")]\n#[test]\nfn ct07_artifact_is_the_lean_proved_disjoint_halves_shape() {\n',
        'carries `#[cfg(target_os="linux")]`',
    ),
]


def run(log: pathlib.Path) -> tuple[int, str]:
    config = subprocess.run(
        [sys.executable, "scripts/test_link_config.py"],
        check=True,
        capture_output=True,
        text=True,
    ).stdout.split()
    result = subprocess.run(
        ["cargo", "test", *config, "-p", "qcore-compiler", "--test", "ct_corpus", "--", "--exact", TEST],
        capture_output=True,
        text=True,
    )
    output = result.stdout + result.stderr
    log.write_text(f"exit {result.returncode}\n{output}")
    return result.returncode, output


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--log-dir", required=True, type=pathlib.Path)
    args = parser.parse_args()
    args.log_dir.mkdir(parents=True, exist_ok=True)
    original = TARGET.read_bytes()
    text = original.decode()
    failures = 0
    for name, old, new, refusal in CONTROLS:
        assert text.count(old) == 1, f"{name}: anchor not unique"
        TARGET.write_bytes(text.replace(old, new).encode())
        try:
            code, output = run(args.log_dir / f"{name}.log")
        finally:
            TARGET.write_bytes(original)
            assert TARGET.read_bytes() == original, f"{name}: restore failed"
        red = code != 0 and refusal in output
        print(f"{name}: exit {code}, {'RED as expected' if red else 'NOT caught'}")
        failures += not red
    code, _ = run(args.log_dir / "baseline.log")
    print(f"baseline (restored): exit {code}")
    failures += code != 0
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
