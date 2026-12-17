#!/usr/bin/env python3
"""The configured thread-entry census at base and tip (card FQ-72).

Usage: census.py OUT_DIR PREP_DIR BASE_BINARY TIP_BINARY

PREP_DIR is a `quirin-audit prepare` output (fluent-bit-clang-source and
fluent-bit-clang-production). Three configured readings of the fixed test's
paths (W47-LOOP-OWNER-TYPED-DISPATCH's census.py, no typed or predefined
facts): `base` (the base binary), `tip` (the tip binary) and `control` (the
tip binary over a database in which every file's commands are replaced by one
command defining their intersection: the earlier reading, which must equal
`base` byte for byte). Each also lists its functions and edges. The files
whose commands disagree on an owned (`FLB_`) name are written to
`disagreements.json`. Read-only on every tree; every exit goes to a file.
"""

import collections
import hashlib
import json
import pathlib
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parents[4]
MODULE = REPO / "providers/quirin-provider-fluent-bit/contracts/fluent_bit/loop_owner.qv"
PATHS = ["src", "plugins", "lib/monkey", "include", "tests/runtime/in_tail.c", "!src/fluent-bit.c"]


def defines(entry):
    words = entry.get("arguments") or entry["command"].split()
    defined, it = set(), iter(words)
    for word in it:
        if word in ("-D", "-U"):
            flag, value = word, next(it, "")
        elif word.startswith("-D"):
            flag, value = "-D", word[2:]
        elif word.startswith("-U"):
            flag, value = "-U", word[2:]
        else:
            continue
        name = value.split("=")[0]
        (defined.add if flag == "-D" else defined.discard)(name)
    return defined


def main():
    out, prep = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    base, tip = sys.argv[3], sys.argv[4]
    out.mkdir(parents=True, exist_ok=False)
    source, production = prep / "fluent-bit-clang-source", prep / "fluent-bit-clang-production"
    database = production / "compile_commands.json"
    entries = json.loads(database.read_text())
    per_file = collections.defaultdict(list)
    for entry in entries:
        per_file[entry["file"]].append(defines(entry))
    disagreements = {}
    for file, sets in sorted(per_file.items()):
        if len(sets) < 2:
            continue
        differing = sorted(set.union(*sets) - set.intersection(*sets))
        owned = [n for n in differing if n.startswith("FLB_")]
        if owned:
            disagreements[str(pathlib.Path(file).relative_to(source))] = {
                "commands": len(sets), "owned_differing": owned}
    (out / "disagreements.json").write_text(json.dumps(disagreements, indent=1, sort_keys=True) + "\n")
    # The control database: one command per file, defining the intersection.
    control_entries, seen = [], set()
    for entry in entries:
        if entry["file"] in seen:
            continue
        seen.add(entry["file"])
        common = set.intersection(*per_file[entry["file"]])
        words = [w for w in (entry.get("arguments") or entry["command"].split())
                 if not (w.startswith("-D") or w.startswith("-U"))]
        words[1:1] = [f"-D{name}" for name in sorted(common)]
        control_entries.append({"directory": entry["directory"], "file": entry["file"],
                                "arguments": words})
    control_db = out / "control-compile_commands.json"
    control_db.write_text(json.dumps(control_entries))
    for name, binary, db in (("base", base, database), ("tip", tip, database),
                             ("control", tip, control_db)):
        configured = [f"--compile-commands={db}", f"--generated-root={production}",
                      "--owned-prefix=FLB_", f"--list-functions={out / name}.functions"]
        with open(out / f"{name}.json", "wb") as stdout, open(out / f"{name}.stderr", "wb") as stderr:
            code = subprocess.run([binary, *configured, str(MODULE), str(source), "-", *PATHS],
                                  stdout=stdout, stderr=stderr, check=False).returncode
        (out / f"{name}.exit").write_text(f"{code}\n")
    with open(out / "inputs.sha256", "w") as handle:
        for path in [database, MODULE, pathlib.Path(base), pathlib.Path(tip)]:
            handle.write(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path}\n")


if __name__ == "__main__":
    main()
