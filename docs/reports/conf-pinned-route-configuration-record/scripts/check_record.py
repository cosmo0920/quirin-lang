#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
#
# Licensed under the Apache License, Version 2.0 (the "License");
# you may not use this file except in compliance with the License.
# You may obtain a copy of the License at
#
#     http://www.apache.org/licenses/LICENSE-2.0
#
# Unless required by applicable law or agreed to in writing, software
# distributed under the License is distributed on an "AS IS" BASIS,
# WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
# See the License for the specific language governing permissions and
# limitations under the License.

"""Recompute the pinned run's `declared_configurations` section independently.

Usage: check_record.py REPORT_JSON CHECKOUT PROFILE_DIRECTORY

Reads the run's report and its `.contracts.json` sidecar, the checkout's compile
database and the profile's declaration file, and derives the section again
without the analyzer: for every declaration, the distinct (directory, command)
records of the file, the one whose `-o` path starts with the declared prefix,
and its command digest. It also requires every analysed unit the database
records under several configurations to be in the section. Exit 1 names each
disagreement.
"""

import hashlib
import json
import pathlib
import shlex
import sys


def output_of(command: str) -> str:
    words = shlex.split(command)
    return words[words.index("-o") + 1] if "-o" in words else ""


def main() -> int:
    report_path, checkout, profile = map(pathlib.Path, sys.argv[1:4])
    checkout = checkout.resolve()
    report = json.loads(report_path.read_text())
    section = json.loads(report_path.with_suffix(".contracts.json").read_text()).get(
        "declared_configurations"
    )
    if section is None:
        print("the sidecar has no declared_configurations section")
        return 1
    declaration_bytes = (profile / "pinned-configurations.json").read_bytes()
    declarations = json.loads(declaration_bytes)["configurations"]
    configurations = {}
    for record in json.loads((checkout / "build/compile_commands.json").read_text()):
        path = (pathlib.Path(record["directory"]) / record["file"]).resolve()
        entry = (record["directory"], record["command"])
        found = configurations.setdefault(path, [])
        if entry not in found:
            found.append(entry)
    problems = []
    if section["declaration_file_sha256"] != hashlib.sha256(declaration_bytes).hexdigest():
        problems.append("the declaration file digest differs")
    used = {(row["file"], row["object_prefix"]): row for row in section["used"]}
    if set(used) != {(d["file"], d["object_prefix"]) for d in declarations}:
        problems.append(f"used {sorted(used)} is not the declared set")
    for declared in declarations:
        records = configurations.get((checkout / declared["file"]).resolve(), [])
        matched = [r for r in records if output_of(r[1]).startswith(declared["object_prefix"])]
        row = used.get((declared["file"], declared["object_prefix"]))
        if row is None or len(matched) != 1:
            problems.append(f"{declared['file']}: {len(matched)} records match")
            continue
        directory, command = matched[0]
        expected = {
            "recorded_configurations": len(records),
            "directory": directory,
            "command_sha256": hashlib.sha256(command.encode()).hexdigest(),
        }
        problems += [f"{declared['file']}: {key} is {row[key]}, not {value}"
                     for key, value in expected.items() if row[key] != value]
    libraries = json.loads((profile / "profile.json").read_text())["libraries"]
    labels = {
        selected["label"] or selected["library"]: selected["library"]
        for selected in json.loads((profile / "audit.json").read_text())["libraries"]
    }
    recorded = {(checkout / file).resolve() for file, _ in used}
    several = checked = 0
    for unit in report["units"]:
        if unit["library"] not in labels:
            continue  # a Monkey unit: its own database, where none is declared
        root = libraries[labels[unit["library"]]]["source_roots"][0]["root"]
        path = (checkout / root / unit["file"]).resolve()
        if path not in configurations:
            path = (checkout / unit["file"]).resolve()
        count = len(configurations.get(path, []))
        checked += 1
        if count == 0:
            problems.append(f"{unit['file']}: no compile record found")
        elif count > 1:
            several += 1
            if path not in recorded:
                problems.append(f"{unit['file']}: {count} configurations and no record")
    for problem in problems:
        print(problem)
    print(f"units checked {checked}, with several configurations {several}, "
          f"declarations {len(declarations)}, recorded uses {len(section['used'])}, "
          f"problems {len(problems)}")
    return 1 if problems else 0


if __name__ == "__main__":
    raise SystemExit(main())
