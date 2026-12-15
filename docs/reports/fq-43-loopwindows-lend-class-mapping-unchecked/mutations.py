#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FQ-43 mutation harness: each mutation must turn composed_window_reach red.

Run from the worktree root through env.sh. Every mutation rewrites one file's
bytes, runs the targeted test through the build slot, restores the original
bytes and asserts the round trip. Per-mutation logs go to
private/fq43-mutations/<id>.log; the summary is printed and written beside
this script as mutations.log.
"""

from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

ROOT = Path.cwd()
HERE = Path(__file__).resolve().parent
LOGS = ROOT / "private" / "fq43-mutations"

LEAN = "proof/QCore/LoopWindows.lean"
RUST = "crates/qcore-core/src/std_buffer.rs"

MUTATIONS = [
    ("M1", "Lean table: Lend's leaf l -> q", LEAN,
     '{ rust := "Lend", leaf := "l"', '{ rust := "Lend", leaf := "q"'),
    ("M2", "Lean table: CopyBind row removed", LEAN,
     '  , { rust := "CopyBind", leaf := "l", event := some (.names "l") }\n', ''),
    ("M3", "Lean table: stale row for a variant that does not exist", LEAN,
     '  , { rust := "Return", leaf := "q", event := some .quiet }\n',
     '  , { rust := "Return", leaf := "q", event := some .quiet }\n'
     '  , { rust := "Gone", leaf := "q", event := some .quiet }\n'),
    ("M4", "Rust window function: Lend moved to the quiet arm", RUST,
     "        | BufferEvent::Release { name }\n"
     "        | BufferEvent::Lend { name, .. } => into.push(WindowName::Binding(name.as_str())),",
     "        | BufferEvent::Release { name } => into.push(WindowName::Binding(name.as_str())),\n"
     "        BufferEvent::Lend { .. } => {}"),
    ("M5", "Rust window function: Extent moved to the quiet arm", RUST,
     "        | BufferEvent::Extent { name, .. }\n",
     ""),
]


def run_test(log: Path) -> int:
    config = subprocess.run([sys.executable, "scripts/test_link_config.py"],
                            check=True, capture_output=True, text=True).stdout.split("\n")
    config = [c for c in config if c]
    cmd = [sys.executable, "scripts/gate_slot.py", "build", "--", "cargo", "test", *config,
           "-p", "qcore-compiler", "--test", "composed_window_reach"]
    with log.open("w") as out:
        return subprocess.run(cmd, stdout=out, stderr=subprocess.STDOUT).returncode


def main() -> int:
    LOGS.mkdir(parents=True, exist_ok=True)
    summary = []
    for ident, what, rel, old, new in MUTATIONS:
        path = ROOT / rel
        original = path.read_bytes()
        text = original.decode()
        assert text.count(old) == 1, f"{ident}: target not unique in {rel}"
        if ident == "M5":
            # Extent leaves the named arm; give it a quiet arm so it compiles.
            text = text.replace(old, "", 1).replace(
                "        BufferEvent::Bind { .. }\n        | BufferEvent::Acquire { .. }",
                "        BufferEvent::Bind { .. }\n        | BufferEvent::Extent { .. }\n"
                "        | BufferEvent::Acquire { .. }", 1)
        else:
            text = text.replace(old, new, 1)
        path.write_bytes(text.encode())
        log = LOGS / f"{ident}.log"
        try:
            code = run_test(log)
        finally:
            path.write_bytes(original)
            assert path.read_bytes() == original, f"{ident}: restore failed"
            os.utime(path)
        failed = [line for line in log.read_text().splitlines()
                  if "panicked" in line or line.startswith("test ") and "FAILED" in line
                  or "error[" in line]
        verdict = "killed" if code != 0 else "SURVIVED"
        summary.append(f"{ident} {verdict} (exit {code}): {what}")
        summary.extend(f"    {line.strip()}" for line in failed[:6])
    log = LOGS / "baseline.log"
    code = run_test(log)
    summary.append(f"baseline after restore: exit {code}")
    text = "\n".join(summary) + "\n"
    (HERE / "mutations.log").write_text(text)
    print(text)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
