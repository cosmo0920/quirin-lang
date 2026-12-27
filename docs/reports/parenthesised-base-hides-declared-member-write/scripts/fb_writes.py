#!/usr/bin/env python3
"""Every write of a contract-declared counter or protocol member in the
preprocessed text of the pinned Fluent Bit input, by how its base is spelled.

Usage: fb_writes.py FB_ROOT [JOBS]     (inside the toolchain env; reads only)

Each compile command is run with -E. A write is an assignment operator, `++` or
`--` beside a place whose last member path is a declared name. Names, not record
types, are matched, so rows of unrelated records appear too.
"""
import collections
import concurrent.futures
import json
import pathlib
import re
import shlex
import subprocess
import sys

COUNTERS = r"users"
CELLS = (r"notification_channels_initialized|notification_channels|ch_parent_events|ch_thread_events"
         r"|ch_events|ingress_queue_channels|(?:event|event_local|notification_event)\s*(?:\.|->)\s*fd")
MEMBER = re.compile(rf"(?:->|\.)\s*(?:{COUNTERS}|{CELLS})\s*\)*\s*(?:\[[^\[\]]*\]\s*)?\)*$")
SUSPECT = re.compile(rf"\b(?:{COUNTERS}|{CELLS})\b")
OPERATOR = re.compile(r"\+\+|--|<<=|>>=|[-+*/%&|^]=|(?<![=!<>])=(?!=)")
STEP_PLACE = re.compile(rf"^\s*[^;=,{{}}]*?(?:->|\.)\s*(?:{COUNTERS}|{CELLS})\b\s*\)*(?:\s*\[[^\[\]]*\])?")
PLAIN = re.compile(r"^[A-Za-z_]\w*\s*->\s*[\w.\[\] ]+$")
MARK = re.compile(r'^# (\d+) "([^"]*)"')


def place_before(text):
    """The lvalue ending `text`, scanning back over balanced brackets."""
    depth, at = 0, len(text)
    while at:
        c = text[at - 1]
        if c in ")]":
            depth += 1
        elif c in "([":
            if depth == 0:
                break
            depth -= 1
        elif depth == 0 and c in ";{},?:=!|+<&" or depth == 0 and c == ">" and text[at - 2:at] != "->":
            break
        at -= 1
    place = text[at:].strip()
    place = re.sub(r"^(?:(?:if|while|for|switch)\s*\(.*?\)\s*|return\s+|else\s+|do\s+)+", "", place)
    return place


def unit(command):
    words = shlex.split(command["command"])
    out = words.index("-o")
    del words[out:out + 2]
    words = [w for w in words if w != "-c"]
    done = subprocess.run(words[:1] + ["-E"] + words[1:], cwd=command["directory"],
                          stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    if done.returncode:
        return command["file"], None
    found = set()
    line, name = 0, ""
    for raw in done.stdout.decode("utf-8", "replace").splitlines():
        mark = MARK.match(raw)
        if mark:
            line, name = int(mark[1]), mark[2]
            continue
        if SUSPECT.search(raw):
            code = re.sub(r'"(?:\\.|[^"\\])*"', '""', raw)
            for operator in OPERATOR.finditer(code):
                before = place_before(code[:operator.start()])
                place = None
                if MEMBER.search(before):
                    place = before
                elif operator[0] in ("++", "--"):
                    after = STEP_PLACE.match(code[operator.end():])
                    place = after and after[0].strip()
                if place and not re.match(r"^[.\[]", place):
                    found.add((name, line, operator[0], re.sub(r"\s+", " ", place)))
        line += 1
    return command["file"], found


def main():
    root = pathlib.Path(sys.argv[1])
    jobs = int(sys.argv[2]) if len(sys.argv) > 2 else 2
    commands = []
    for database in ("fluent-bit-clang-production/compile_commands.json", "monkey/monkey-build/compile_commands.json"):
        commands += json.loads((root / database).read_text())
    rows, failed = collections.defaultdict(set), []
    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        for source, found in pool.map(unit, commands):
            if found is None:
                failed.append(source)
            for row in found or ():
                rows[row].add(source)
    print(f"units {len(commands)}; preprocessing failed {len(failed)}; distinct writes {len(rows)}")
    for source in failed:
        print("failed", source.replace(str(root), ""))
    for kind in ("other", "plain"):
        print(f"\n== base spelled {'NAME ->' if kind == 'plain' else 'any other way'}")
        for (name, line, operator, place), units in sorted(rows.items()):
            if (kind == "plain") == bool(PLAIN.match(place)):
                print(f"{name.replace(str(root) + '/', '')}:{line}: {place} {operator}  [{len(units)} units]")


if __name__ == "__main__":
    main()
