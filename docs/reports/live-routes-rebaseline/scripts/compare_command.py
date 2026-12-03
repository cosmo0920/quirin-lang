#!/usr/bin/env python3
"""LIVE-ROUTES-REBASELINE: compare one unit's compile command in a fresh
preparation with a committed echo of the original preparation's command
(docs/reports/cjson-detach-same-item/artifacts/actual-frame/
production-preprocess-1/command.json records the original corpus
database's argv for one librdkafka unit; docs/reports/plugin-premise-
decomposition/measurements/{system,slice}/time-preprocess-command.json one
unit's command of the original system and slice databases), after replacing each side's
checkout prefix. Prints the compiler and every argument only one side has.

usage: compare_command.py ORIGINAL_COMMAND_JSON ORIGINAL_PREFIX DATABASE NEW_PREFIX
"""
import json
import shlex
import sys


def main():
    original_path, original_prefix, database, new_prefix = sys.argv[1:5]
    original = json.load(open(original_path, encoding="utf-8"))
    recorded = original["argv"] if "argv" in original else original["command"]
    argv = [arg.replace(original_prefix, "<root>") for arg in recorded]
    source = next(arg for arg in argv if arg.endswith(".c"))
    entries = json.load(open(database, encoding="utf-8"))
    match = None
    for entry in entries:
        if entry["file"].replace(new_prefix, "<root>") == source:
            match = entry
    if match is None:
        print(f"unit {source} is absent from {database}")
        return 1
    fresh = shlex.split(match["command"]) if "command" in match else match["arguments"]
    fresh = [arg.replace(new_prefix, "<root>") for arg in fresh]
    print(f"unit: {source}")
    print(f"compiler: original {argv[0]}, fresh {fresh[0]}")
    print("original only:", [a for a in argv[1:] if a not in fresh[1:]])
    print("fresh only:", [a for a in fresh[1:] if a not in argv[1:]])
    return 0


if __name__ == "__main__":
    sys.exit(main())
