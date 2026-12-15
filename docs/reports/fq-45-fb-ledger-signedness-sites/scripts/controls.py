#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""FQ-45: positive and mutation controls for signedness.py.

    python3 controls.py FLUENT_BIT_GIT OUT_DIR

Runs the reading unmutated at 046accf6 (must exit 0) and once per mutation
(each must exit 1 naming the check it breaks), and writes OUT_DIR/controls.json.
The mutations are in-memory edits of the text `git show` returns; the clone is
never written.
"""

import json
import subprocess
import sys
from pathlib import Path

REPO, OUT_DIR = sys.argv[1], Path(sys.argv[2])
HERE = Path(__file__).resolve().parent
SB = "plugins/in_storage_backlog/sb.c"
IC = "src/flb_input_chunk.c"
CHUNK_C = "lib/chunkio/src/cio_chunk.c"
STREAM_C = "lib/chunkio/src/cio_stream.c"
FILE_C = "lib/chunkio/src/cio_file.c"

# (id, mutation, the check that must fail)
MUTATIONS = [
    ("chunk_size_signed", f"{SB}|    size_t                  chunk_size;|    ssize_t                 chunk_size;",
     "sb.chunk_size_decl"),
    ("real_size_extra_minus_one", f"{CHUNK_C}|        if (cf->fs_size == 0) {{\n            return cio_file_real_size(cf);|        if (cf->fs_size == 0) {{\n            return -1;",
     "chunk.real_size_returns"),
    ("file_real_size_minus_one", f"{FILE_C}|    if (ret != CIO_OK) {{\n        return 0;|    if (ret != CIO_OK) {{\n        return -1;",
     "file.real_size_returns"),
    ("open_default_backend", f"{CHUNK_C}|    void *backend = NULL;|    void *backend = ch;",
     "chunk.open_backend_null"),
    ("open_no_null_test", f"{CHUNK_C}|    if (!backend) {{|    if (0) {{",
     "chunk.open_null_backend"),
    ("second_type_store", f"{STREAM_C}|    st->parent = ctx;|    st->parent = ctx;\n    st->type = 7;",
     "writers.type"),
    ("release_unguarded", f"{IC}|    if (required_space_remainder > 0) {{\n        result = sb_release_output_queue_space(|    if (required_space_remainder >= 0) {{\n        result = sb_release_output_queue_space(",
     "ic.remainder_guard"),
    ("release_second_call", f"{IC}|    (void) result;|    sb_release_output_queue_space(output_plugin, &required_space_remainder);\n    (void) result;",
     "ic.single_call"),
    ("released_signed", f"{SB}|    size_t               released_space;|    ssize_t              released_space;",
     "sb.released_decl"),
]


def run(tag, mutation):
    out = OUT_DIR / f"{tag}.json"
    args = [sys.executable, "-I", str(HERE / "signedness.py"), REPO, "046accf6", str(out)]
    if mutation:
        args.append(mutation.replace("{{", "{"))
    proc = subprocess.run(args, capture_output=True, text=True)
    failures = json.loads(out.read_text())["failures"] if out.exists() else [proc.stderr.strip()]
    return proc.returncode, failures


OUT_DIR.mkdir(parents=True, exist_ok=True)
rows = []
code, failures = run("positive", None)
rows.append({"id": "positive", "exit": code, "failures": failures, "ok": code == 0 and not failures})
for tag, mutation, breaks in MUTATIONS:
    code, failures = run(tag, mutation)
    named = any(f.startswith(f"{breaks}:") for f in failures)
    rows.append({"id": tag, "exit": code, "expected_failure": breaks, "failures": failures,
                 "ok": code == 1 and named})
summary = {"schema": "fq-45-signedness-controls/1", "controls": rows,
           "all_ok": all(r["ok"] for r in rows)}
(OUT_DIR / "controls.json").write_text(json.dumps(summary, indent=1, sort_keys=True) + "\n")
for r in rows:
    print(("ok  " if r["ok"] else "BAD ") + r["id"], r["exit"], r.get("expected_failure", ""))
sys.exit(0 if summary["all_ok"] else 1)
