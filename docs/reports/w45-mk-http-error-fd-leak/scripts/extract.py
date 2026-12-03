#!/usr/bin/env python3
"""extract.py RUN_DIR OUT_JSON -- W45-MK-HTTP-ERROR-FD-LEAK: copy, verbatim,
mk_http_error's row(s) and its unit's summary fields out of an opt-in current
run's resource-diagnostics.json, with the console lines that name the unit and
the run-level verdict tally, and the SHA-256 of every file read. Nothing is
rewritten: each value is the audit's own JSON value or console line."""
import hashlib
import json
import os
import sys

UNIT = "lib/monkey/mk_server/mk_http.c"


def sha(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def main():
    run, out = sys.argv[1], sys.argv[2]
    report = os.path.join(run, "resource-diagnostics.json")
    console = os.path.join(run, "console.log")
    data = json.load(open(report))
    units = [u for u in data["units"] if u["file"] == UNIT]
    extract = {
        "schema": "w45-mk-http-error-fd-leak-extract/1",
        "report": "resource-diagnostics.json",
        "report_sha256": sha(report),
        "console_sha256": sha(console),
        "fluent_bit_revision": data.get("fluent_bit_revision"),
        "units": [],
        "console_lines": [],
    }
    for u in units:
        extract["units"].append({
            "file": u["file"],
            "library": u.get("library"),
            "status": u["status"],
            "diagnostic_counts": u.get("diagnostic_counts"),
            "raw_source_sha256": u["compile_configuration"].get("raw_source_sha256"),
            "source_revision": u["compile_configuration"].get("source_revision"),
            "compile_directory": u["compile_configuration"].get("directory"),
            "compile_arguments": u["compile_configuration"]["compile_task_identity"]["arguments"],
            "mk_http_error_rows": [f for f in u["functions"] if f["function"] == "mk_http_error"],
        })
    lines = open(console).read().splitlines()
    for i, line in enumerate(lines, 1):
        if "mk_server/mk_http.c: " in line and line.startswith("  monkey/") \
                or line.startswith("current revision: ") \
                or "mk_http_error" in line:
            extract["console_lines"].append({"line": i, "text": line})
            if line.startswith("  monkey/lib/monkey/mk_server/mk_http.c"):
                extract["console_lines"].append({"line": i + 1, "text": lines[i]})
    with open(out, "w") as f:
        json.dump(extract, f, indent=1)
        f.write("\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
