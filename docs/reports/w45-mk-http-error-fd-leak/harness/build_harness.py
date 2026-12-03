#!/usr/bin/env python3
"""W45-MK-HTTP-ERROR-FD-LEAK: compile fd_harness.c with the audited unit's
own preprocessor and language flags and link it against the objects
build_monkey.py produced.

    python3 build_harness.py COMPILE_DB OBJ_DIR OUT_BINARY [--asan]

The -I, -D and -std flags are taken verbatim from mk_server/mk_http.c's
entry in COMPILE_DB (read only; the Fluent Bit production database's
lib/monkey/mk_server/mk_http.c entry for the audited configuration), so the harness sees the same structure
layouts as the audited translation unit.
"""
import json
import os
import shlex
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))


def main():
    db, obj_dir, out = sys.argv[1], sys.argv[2], os.path.abspath(sys.argv[3])
    asan = "--asan" in sys.argv[4:]
    entry = next(e for e in json.load(open(db))
                 if e["file"].endswith("/mk_server/mk_http.c"))
    argv = shlex.split(entry["command"])
    flags = [a for a in argv if a.startswith(("-I", "-D", "-std="))]
    objects = open(os.path.join(obj_dir, "objects.txt")).read().split()
    cmd = [argv[0], *flags, "-g", "-O0"]
    if asan:
        cmd += ["-fsanitize=address", "-fno-omit-frame-pointer"]
    cmd += ["-o", out, os.path.join(HERE, "fd_harness.c"), *objects,
            "-lssl", "-lcrypto", "-lpthread", "-ldl", "-lm"]
    print(shlex.join(cmd))
    return subprocess.run(cmd).returncode


if __name__ == "__main__":
    sys.exit(main())
