#!/usr/bin/env python3
"""W45-MK-HTTP-ERROR-FD-LEAK: compile the audited Monkey's own translation
units, with their own compile commands, into an object directory outside
Monkey's tree.

    python3 build_monkey.py COMPILE_DB OUT_DIR [--asan]

Reads COMPILE_DB (read only): the Fluent Bit production database
(fluent-bit-clang-production/compile_commands.json, whose lib/monkey entries
are the configuration the --monkey-linked audit analyses) or the standalone
monkey-build/compile_commands.json. Only entries whose file lies in Monkey's
tree (lib/monkey/ or monkey-source/) are taken, and of those every entry of the static targets the server core links
(mk_server's monkey-core-static, mk_core, rbtree, regex, co, and
the bundled libevent's event_static, mk_core's configured event backend), runs the
recorded command unchanged except that `-o` points into OUT_DIR and, with
--asan, `-fsanitize=address -fno-omit-frame-pointer` is appended. Nothing is
written under the prepared tree: the commands run from OUT_DIR, and their
`-o` paths are absolute. Writes OUT_DIR/objects.txt and OUT_DIR/build.json
(each entry's file, exit, and the argv as run).
"""
import json
import os
import shlex
import subprocess
import sys

TARGETS = (
    "mk_server/CMakeFiles/monkey-core-static",
    "mk_core/CMakeFiles/mk_core",
    "deps/rbtree/CMakeFiles/rbtree",
    "deps/regex/CMakeFiles/regex",
    "deps/flb_libco/CMakeFiles/co",
    "mk_core/deps/libevent/CMakeFiles/event_static",
)


def main():
    db, out = sys.argv[1], os.path.abspath(sys.argv[2])
    asan = "--asan" in sys.argv[3:]
    os.makedirs(out, exist_ok=True)
    entries = json.load(open(db))
    records, objects, failed = [], [], 0
    for e in entries:
        if not ("/lib/monkey/" in e["file"] or "/monkey-source/" in e["file"]):
            continue
        out_path = "/" + e["output"]
        if not any("/" + t + ".dir/" in out_path for t in TARGETS):
            continue
        argv = shlex.split(e["command"])
        i = argv.index("-o")
        obj = os.path.join(out, e["output"].replace("/", "__"))
        argv[i + 1] = obj
        if asan:
            argv += ["-fsanitize=address", "-fno-omit-frame-pointer"]
        r = subprocess.run(argv, cwd=out, capture_output=True, text=True)
        records.append({"file": e["file"], "exit": r.returncode, "argv": argv,
                        "stderr_tail": r.stderr[-2000:]})
        if r.returncode:
            failed += 1
        else:
            objects.append(obj)
    with open(os.path.join(out, "objects.txt"), "w") as f:
        f.write("\n".join(objects) + "\n")
    with open(os.path.join(out, "build.json"), "w") as f:
        json.dump(records, f, indent=1)
    print(f"compiled {len(objects)} failed {failed}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
