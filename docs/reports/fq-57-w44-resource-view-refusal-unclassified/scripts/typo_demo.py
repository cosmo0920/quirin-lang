#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Card FQ-57: show on the real tree that a typo'd resource module makes
`providers/contracts.py check` and `sync` fail instead of leaving it out of
its crate's resource view. The fixture is temporary: the module's bytes are
rewritten, both commands run, and the original bytes are restored and their
SHA-256 asserted; `git status` under providers/ must be unchanged by both
runs (nothing written but the fixture). Run from the repository root; writes one JSON record to the
path given as its only argument."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys

MODULE = Path("providers/quirin-provider-msgpack/contracts/msgpack/sbuffer.qv")
CASES = {
    "clause-typo": ("resource_released(sbuf, nullable)", "resource_relased(sbuf, nullable)"),
    "selector-typo": ("requires resource_contract_v1;", "requires resource_contrct_v1;"),
}


def status():
    return subprocess.run(["git", "status", "--porcelain", "--untracked-files=all",
                           "--", "providers"], capture_output=True,
                          text=True, check=True).stdout


def main():
    out = Path(sys.argv[1])
    original = MODULE.read_bytes()
    digest = hashlib.sha256(original).hexdigest()
    before = status()
    record = {"module": str(MODULE), "sha256": digest, "cases": {}}
    try:
        for name, (old, new) in CASES.items():
            text = original.decode()
            assert old in text, (name, old)
            MODULE.write_bytes(text.replace(old, new).encode())
            runs = {}
            for action in ("check", "sync"):
                done = subprocess.run([sys.executable, "providers/contracts.py", action],
                                      capture_output=True, text=True)
                runs[action] = {"exit": done.returncode, "stderr": done.stderr.strip()}
            changed = sorted(set(status().splitlines()) - set(before.splitlines()))
            record["cases"][name] = {"runs": runs, "tree_changes_besides_fixture": [
                line for line in changed if not line.endswith(str(MODULE))]}
    finally:
        MODULE.write_bytes(original)
    assert hashlib.sha256(MODULE.read_bytes()).hexdigest() == digest
    assert status() == before
    done = subprocess.run([sys.executable, "providers/contracts.py", "check"],
                          capture_output=True, text=True)
    record["restored_check_exit"] = done.returncode
    out.write_text(json.dumps(record, indent=2) + "\n")


if __name__ == "__main__":
    main()
