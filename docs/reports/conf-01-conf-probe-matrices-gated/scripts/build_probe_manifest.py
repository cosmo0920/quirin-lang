#!/usr/bin/env python3
# SPDX-License-Identifier: Apache-2.0
"""Build probe-matrices.json for card CONF-01 (CONF-PROBE-MATRICES-GATED).

Rows and their *recorded* outcomes come only from frozen evidence:

- V04: docs/reports/remaining-v04/probe_run.log (full diagnostics).
- D01: docs/reports/remaining-d01/probes/probe_log_after.txt (full).
- V07: docs/reports/remaining-v07/probes/probe_log.txt (full, 41 rows).
- V05, V06: the report tables (exit and first code, emitted constant, or
  observation outcome and message fragment); V06's sources are its probe
  scripts' templates, V05's are reconstructed from its prose (not archived).

The *current* outcome of a row is read from the observation files the Rust
test writes (`QUIRIN_CONF_PROBES_OBSERVE=<dir> cargo test -p qcorec --test
conformance_probe_matrices`), passed here as `--observed <dir>`. Without
`--observed`, existing pinned outcomes are kept. A row whose current outcome
does not reproduce the recorded one must carry a hand-written attribution in
DRIFT below; the script refuses to write otherwise, and the test refuses the
same mismatch.

Usage: python3 build_probe_manifest.py [--observed DIR] [--check]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
REPORT = Path(__file__).resolve().parents[1]
OUT = REPORT / "probe-matrices.json"

V04 = "docs/reports/remaining-v04"
V07 = "docs/reports/remaining-v07/probes"
D01 = "docs/reports/remaining-d01/probes"
IMPORT = "#import std.concurrency;\n"

HEADER = re.compile(r"^(?P<path>.*):(?P<line>\d+):(?P<col>\d+): (?P<code>Q\d{3}): (?P<msg>.*)$")


def stem(name: str) -> str:
    base = re.split(r"[/\\]", name)[-1]
    return base.rsplit(".", 1)[0] if "." in base else base


def recorded_from_log(lines: list[str], exit_code: int) -> dict:
    diagnostics, stdout = [], []
    for line in lines:
        match = HEADER.match(line)
        if match:
            diagnostics.append(
                f"{stem(match['path'])}:{match['line']}:{match['col']}: {match['code']}: {match['msg']}"
            )
        elif line.startswith("checked "):
            stdout.append(line)
    recorded = {"exit": exit_code, "diagnostics": diagnostics}
    if exit_code == 0:
        recorded["stdout"] = "\n".join(stdout)
    return recorded


def probe_file(directory: str, name_stem: str) -> dict:
    matches = sorted((ROOT / directory).glob(f"{name_stem}.q?"))
    if len(matches) != 1:
        raise SystemExit(f"{directory}/{name_stem}: {len(matches)} candidates")
    path = matches[0].relative_to(ROOT).as_posix()
    return {"name": matches[0].name, "path": path}


# ---------------------------------------------------------------------- V04


def v04_rows() -> list[dict]:
    text = (ROOT / V04 / "probe_run.log").read_text()
    sections = re.split(r"^===== ", text, flags=re.M)[1:]
    multi = {
        "P25+P26": ["P25-multifile-a", "P26-multifile-b-badaxis"],
        "P26+P25": ["P26-multifile-b-badaxis", "P25-multifile-a"],
        "P25+P27": ["P25-multifile-a", "P27-multifile-b-splitdim"],
    }
    rows = []
    for index, section in enumerate(sections, start=1):
        lines = section.splitlines()
        label = lines[0].strip()
        exit_code = int(re.search(r"^--- exit: (\d+)", section, re.M).group(1))
        if "--- output" in section:
            body = section.split("--- output\n", 1)[1].split("--- exit:", 1)[0]
        else:
            body = "\n".join(lines[1:]).split("--- exit:", 1)[0]
        key = label.split(" ")[0]
        stems = multi.get(key, [key])
        rows.append(
            {
                "id": str(index),
                "label": label,
                "command": ["check"],
                "files": [probe_file(f"{V04}/probes", s) for s in stems],
                "recorded": recorded_from_log(body.splitlines(), exit_code),
            }
        )
    return rows


# ---------------------------------------------------------------------- D01


def d01_rows() -> list[dict]:
    text = (ROOT / D01 / "probe_log_after.txt").read_text()
    sections = re.split(r"^=== ", text, flags=re.M)[1:]
    files = [
        ["d01_boundary_first", "d01_boundary_second"],
        ["P21_span_line4"],
        ["P22_span_dupaxis"],
        ["P28_byte_offsets"],
        ["P25_multifile_dimension", "P26_multifile_badaxis"],
        ["P26_multifile_badaxis", "P25_multifile_dimension"],
        ["P25_multifile_dimension", "P27_multifile_goodaxis"],
    ]
    assert len(sections) == len(files)
    rows = []
    for index, (section, stems) in enumerate(zip(sections, files), start=1):
        lines = section.splitlines()
        exit_code = int(re.search(r"^exit=(\d+)", section, re.M).group(1))
        rows.append(
            {
                "id": f"D{index}",
                "label": lines[0].strip(),
                "command": ["check"],
                "files": [probe_file(D01, s) for s in stems],
                "recorded": recorded_from_log(lines[1:], exit_code),
            }
        )
    return rows


# ---------------------------------------------------------------------- V07


def v07_rows() -> list[dict]:
    text = (ROOT / V07 / "probe_log.txt").read_text()
    sections = re.split(r"^===== ", text, flags=re.M)[1:]
    rows = []
    for section in sections:
        lines = section.splitlines()
        label = lines[0].strip()
        argv = lines[1].removeprefix("$ qcorec ").split()
        exit_code = int(re.search(r"^EXIT=(\d+)", section, re.M).group(1))
        command, plugins, inputs = [argv[0]], None, []
        rest = argv[1:]
        while rest:
            word = rest.pop(0)
            if word == "--plugins":
                target = rest.pop(0)
                plugins = "empty" if target.endswith("plugins_empty.json") else "enabled"
            elif word == "-o":
                rest.pop(0)
            else:
                inputs.append(stem(word))
        row = {
            "id": label.split("_")[0],
            "label": label,
            "command": command,
            "files": [probe_file(V07, s) for s in inputs],
            "recorded": recorded_from_log(lines[2:], exit_code),
        }
        if plugins:
            row["plugins"] = plugins
        if label.startswith("a10e"):
            row["message_cut"] = "QP006: "
        rows.append(row)
    assert len(rows) == 41, len(rows)
    return rows


MASKED = {
    "b01", "b02", "b03", "b04", "b05", "b06", "b07", "b08", "b09", "b10",
    "c01", "c02", "c03", "c04", "c05", "c06", "c07", "c08", "c09",
    "a15", "d02", "a09b", "a10c",
}


def needs_import(path: str) -> bool:
    text = (ROOT / path).read_text()
    return any(word in text for word in ("concurrency checked", "with lock", "thread scope"))


def v07_import_rows(verbatim: list[dict]) -> list[dict]:
    rows = []
    for row in verbatim:
        if row["id"] not in MASKED:
            continue
        files = []
        for spec in row["files"]:
            spec = dict(spec)
            if needs_import(spec["path"]):
                spec["prepend"] = IMPORT
                spec["line_offset"] = 1
            files.append(spec)
        adapted = {k: v for k, v in row.items() if k not in ("files", "current", "drift")}
        adapted["id"] = row["id"] + "+import"
        adapted["files"] = files
        rows.append(adapted)
    assert len(rows) == 23, len(rows)
    return rows


# ---------------------------------------------------------------------- V05

V05_SOURCES = [
    (
        "control",
        "loop-free control (examples/cycle12.qr shape)",
        "error Failure { Failed; }\nfn main() -> i32 {\n  let handle = qcore_acquire(7, true, Failure);\n  qcore_check(true, Failure);\n  drop handle;\n  return 42;\n}\n",
        {"exit": 0, "stdout": "checked 1 function(s); entry `main`"},
    ),
    (
        "outer-handle",
        "`while` around a check, outer live handle",
        "error Failure { Failed; }\nfn main() -> i32 {\n  let handle = qcore_acquire(7, true, Failure);\n  while true {\n    qcore_check(true, Failure);\n  }\n  drop handle;\n  return 0;\n}\n",
        {"exit": 1, "first_code": "Q500"},
    ),
    (
        "balanced",
        "`while` with a balanced acquire/drop body",
        "error Failure { Failed; }\nfn main() -> i32 {\n  while true {\n    let h = qcore_acquire(8, true, Failure);\n    drop h;\n  }\n  return 0;\n}\n",
        {"exit": 1, "first_code": "Q500"},
    ),
    (
        "leaking",
        "`while` with a nonzero-net (leaking) body",
        "error Failure { Failed; }\nfn main() -> i32 {\n  while true {\n    let h = qcore_acquire(8, true, Failure);\n  }\n  return 0;\n}\n",
        {"exit": 1, "first_code": "Q500"},
    ),
]


def v05_rows() -> list[dict]:
    return [
        {
            "id": ident,
            "label": label,
            "command": ["check"],
            "files": [{"name": f"v05_{ident.replace('-', '_')}.qr", "text": text}],
            "recorded": recorded,
        }
        for ident, label, text, recorded in V05_SOURCES
    ]


# ---------------------------------------------------------------------- V06

MAX128 = "170141183460469231731687303715884105727"
MIN128 = "-170141183460469231731687303715884105728"

# (id, body, recorded exit, recorded first code or None): probe_i32.sh / Table A.
TABLE_A = [
    ("A01", "return 2147483647;", 0, None),
    ("A02", "return -2147483648;", 0, None),
    ("A03", "return 2147483648;", 1, "Q020"),
    ("A04", "return -2147483649;", 1, "Q020"),
    ("A05", "return 0;", 0, None),
    ("A06", "return -0;", 0, None),
    ("A07", "return - 2147483648;", 0, None),
    ("A08", "return -\n2147483648;", 0, None),
    ("A09", "return --2147483648;", 1, "Q020"),
    ("A10", "return -(-1);", 1, "Q020"),
    ("A11", "return (1);", 1, "Q020"),
    ("A12", "return 00000000002147483647;", 0, None),
    ("A13", "return -00000000002147483648;", 0, None),
    ("A14", "return 00000000002147483648;", 1, "Q020"),
    ("A15", "return -00000000002147483649;", 1, "Q020"),
    ("A16", "return 999999999999999999999999999999999999999999;", 1, "Q020"),
    ("A17", "return -999999999999999999999999999999999999999999;", 1, "Q020"),
    ("A18", f"return {MAX128};", 1, "Q020"),
    ("A19", f"return {MIN128};", 1, "Q020"),
    ("A20", "return +1;", 1, "Q020"),
    ("A21", "return 2_147_483_647;", 1, "Q013"),
    ("A22", "return 0x7fffffff;", 1, "Q013"),
    ("A23", "return 2147483647 + 1;", 1, "Q020"),
    ("A24", "return -2147483648 - 1;", 1, "Q020"),
    ("A25", "return 1 + 1;", 1, "Q020"),
    ("A26", "return 2147483647.0;", 1, "Q020"),
    ("A27", "return 4294967296;", 1, "Q020"),
    ("A28", "return 4294967295;", 1, "Q020"),
    ("A29", "return -4294967296;", 1, "Q020"),
    ("A30", "return -1;", 0, None),
    ("A31", "return -18446744073709551616;", 1, "Q020"),
    ("A32", "return 9223372036854775808;", 1, "Q020"),
    ("A33", "return -9223372036854775808;", 1, "Q020"),
    ("A34", None, 1, "Q020"),
    ("A35", None, 0, None),
]

# probe_i32_value.sh / Table A2: (id, body, recorded emitted constant).
TABLE_A2 = [
    ("V01", "return 2147483647;", "INT32_C(2147483647)"),
    ("V02", "return -2147483648;", "INT32_MIN"),
    ("V03", "return 0;", "INT32_C(0)"),
    ("V04", "return -0;", "INT32_C(0)"),
    ("V05", "return - 2147483648;", "INT32_MIN"),
    ("V06", "return 00000000002147483647;", "INT32_C(2147483647)"),
    ("V07", "return -00000000002147483648;", "INT32_MIN"),
    ("V08", "return -1;", "(-INT32_C(1))"),
    ("V09", "return 000001;", "INT32_C(1)"),
]

# probe_i32_tasks.sh / Table A3: (id, route, literal, recorded exit).
TABLE_A3 = [
    ("T01", "bind", "2147483647", 0),
    ("T02", "bind", "-2147483648", 0),
    ("T03", "bind", "2147483648", 1),
    ("T04", "bind", "-2147483649", 1),
    ("T05", "bind", "0", 0),
    ("T06", "bind", "-0", 0),
    ("T07", "bind", "- 2147483648", 0),
    ("T08", "bind", "00000000002147483647", 0),
    ("T09", "bind", "-00000000002147483648", 0),
    ("T10", "bind", "00000000002147483648", 1),
    ("T11", "bind", "-00000000002147483649", 1),
    ("T12", "bind", "4294967296", 1),
    ("T13", "bind", "-4294967296", 1),
    ("T14", "bind", "18446744073709551615", 1),
    ("T15", "bind", "-18446744073709551615", 1),
    ("T16", "bind", "18446744073709551616", 1),
    ("T17", "bind", "-18446744073709551616", 1),
    ("T18", "bind", MIN128, 1),
    ("T19", "bind", "--2147483648", 1),
    ("T20", "bind", "-(-1)", 1),
    ("R01", "return", "2147483647", 0),
    ("R02", "return", "-2147483648", 0),
    ("R03", "return", "2147483648", 1),
    ("R04", "return", "-2147483649", 1),
    ("R05", "return", "-0", 0),
    ("R06", "return", "-18446744073709551616", 1),
]

# Table A2's hand-transcribed task-route emit checks (V10, V11).
TASK_EMIT = [
    ("V10", "-2147483648", "(-INT32_C(2147483647) - INT32_C(1))"),
    ("V11", "-0", "INT32_C(0)"),
]

# probe_adjacent_naturals.sh / Table C: (id, annotation, exit, first code).
TABLE_C = [
    ("U01", "use one", 1, "Q100"),
    ("U02", "use 18446744073709551615", 1, "Q100"),
    ("U03", "use 18446744073709551616", 1, "Q000"),
    ("U04", "use [0, 18446744073709551616]", 1, "Q000"),
    ("U05", "use -1", 1, "Q000"),
    ("U06", "use 0", 0, None),
]


def task_source(route: str, literal: str) -> str:
    if route == "bind":
        return (
            "concurrency checked;\n"
            "fn worker(x: i32) -> i32 { return x; }\n"
            "fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {\n"
            f"    let x = {literal};\n"
            "    thread scope s {\n"
            "        let h = spawn s worker(copy x)?;\n"
            "        let r = join move h;\n"
            "        let y = r?;\n"
            "        return y;\n"
            "    }\n"
            "}\n"
        )
    return (
        "concurrency checked;\n"
        f"fn worker(x: i32) -> i32 {{ return {literal}; }}\n"
        "fn main() -> i32 effects { throws<SpawnError>, spawn, join, may_block } {\n"
        "    let x = 1;\n"
        "    thread scope s {\n"
        "        let h = spawn s worker(copy x)?;\n"
        "        let r = join move h;\n"
        "        let y = r?;\n"
        "        return y;\n"
        "    }\n"
        "}\n"
    )


def recorded_code(exit_code: int, code: str | None) -> dict:
    return {"exit": exit_code} if code is None else {"exit": exit_code, "first_code": code}


def v06_cli_rows() -> list[dict]:
    rows = []
    for ident, body, exit_code, code in TABLE_A:
        if ident == "A34":
            text = "fn main() -> unit { return 0; }\n"
        elif ident == "A35":
            text = "fn main() -> unit { return; }\n"
        else:
            text = f"fn main() -> i32 {{ {body} }}\n"
        rows.append(
            {
                "id": ident,
                "label": "Table A, route (a) source return literal",
                "command": ["check"],
                "files": [{"name": f"{ident}.qr", "text": text}],
                "recorded": recorded_code(exit_code, code),
            }
        )
    for ident, body, constant in TABLE_A2:
        rows.append(
            {
                "id": ident,
                "label": "Table A2, route (a2) emitted constant",
                "command": ["emit"],
                "files": [{"name": f"{ident}.qr", "text": f"fn main() -> i32 {{ {body} }}\n"}],
                "emitted_marker": "q_result.value =",
                "recorded": {"exit": 0, "emitted": constant},
            }
        )
    rows.extend(task_rows(adapted=False))
    for ident, annotation, exit_code, code in TABLE_C:
        rows.append(
            {
                "id": ident,
                "label": "Table C, adjacent unsigned literal family",
                "command": ["check"],
                "files": [
                    {
                        "name": f"{ident}.qr",
                        "text": f"fn f(x: i32 {annotation}) -> unit {{ return; }} fn main() -> unit {{ return; }}\n",
                    }
                ],
                "recorded": recorded_code(exit_code, code),
            }
        )
    assert len(rows) == 78, len(rows)
    return rows


def task_rows(adapted: bool) -> list[dict]:
    suffix = "+import" if adapted else ""
    rows = []
    for ident, route, literal, exit_code in TABLE_A3:
        spec = {"name": f"{ident}.qr", "text": task_source(route, literal)}
        if adapted:
            spec.update(prepend=IMPORT, line_offset=1)
        rows.append(
            {
                "id": ident + suffix,
                "label": f"Table A3, route (a3) checked-task scalar operand ({route})",
                "command": ["check"],
                "files": [spec],
                "recorded": recorded_code(exit_code, None if exit_code == 0 else "Q500"),
            }
        )
    for ident, literal, constant in TASK_EMIT:
        spec = {"name": f"{ident}.qr", "text": task_source("bind", literal)}
        if adapted:
            spec.update(prepend=IMPORT, line_offset=1)
        rows.append(
            {
                "id": ident + suffix,
                "label": "Table A2, task-route emitted constant (hand-transcribed in V06)",
                "command": ["emit"],
                "files": [spec],
                "emitted_marker": "value = (struct qcore_task_value){",
                "recorded": {"exit": 0, "emitted": constant},
            }
        )
    return rows


# probe_i128/src/main.rs / Table B: (id, outcome, predicate, message fragment).
TABLE_B = [
    ("B01", "Checked", f"maximum == {MAX128}", None),
    ("B02", "Checked", f"minimum == {MIN128}", None),
    ("B03", "Rejected", f"0 == {int(MAX128) + 1}", "invalid predicate integer"),
    ("B04", "Rejected", f"0 == {int(MIN128) - 1}", "invalid predicate integer"),
    ("B05", "Checked", "0 == 0", None),
    ("B06", "Checked", "-0 == 0", None),
    ("B07", "Checked", "-0 == -0", None),
    ("B08", "Checked", f"- {MIN128[1:]} == minimum", None),
    ("B09", "Rejected", f"--{MIN128[1:]} == 0", "predicate overflow"),
    ("B10", "Checked", f"-(-{MAX128}) == maximum", None),
    ("B11", "Rejected", f"-(-{MIN128[1:]}) == 0", "predicate overflow"),
    ("B12", "Rejected", f"+{MAX128} == maximum", "unsupported predicate term"),
    ("B13", "Checked", f"000{MAX128} == maximum", None),
    ("B14", "Rejected", f"000{int(MAX128) + 1} == 0", "invalid predicate integer"),
    ("B15", "Checked", f"-000{MIN128[1:]} == minimum", None),
    ("B16", "Rejected", f"-000{int(MIN128[1:]) + 1} == 0", "invalid predicate integer"),
    ("B17", "Checked", "0000 == 0", None),
    ("B18", "Rejected", "-minimum == maximum", "predicate overflow"),
    ("B19", "Rejected", "minimum - 1 == 0", "predicate overflow"),
    ("B20", "Rejected", "0 - minimum == 0", "predicate overflow"),
    ("B21", "Rejected", "minimum * -1 == 0", "predicate overflow"),
    ("B22", "Rejected", "minimum + minimum == 0", "predicate overflow"),
    ("B23", "Checked", f"minimum + 1 == -{int(MAX128)}", None),
    ("B24", "Checked", "minimum - minimum == 0", None),
    ("B25", "Checked", "-(minimum + 1) == maximum", None),
    ("B26", "Rejected", "maximum + 1 == 0", "predicate overflow"),
    ("B27", "Rejected", "maximum * 2 == 0", "predicate overflow"),
    ("B28", "Rejected", "maximum + maximum == 0", "predicate overflow"),
    ("B29", "Checked", "maximum - maximum == 0", None),
    ("B30", "Checked", "-maximum == minimum + 1", None),
    ("B31", "Rejected", f"{MAX128} * {MAX128} == 0", "predicate overflow"),
    ("B32", "Rejected", f"{MIN128} - 1 == 0", "predicate overflow"),
    ("B33", "Rejected", f"{MAX128} + 1 == 0", "predicate overflow"),
    ("B34", "Rejected", "minimum / -1 == 0", "unsupported predicate syntax"),
    ("B35", "Rejected", "minimum % -1 == 0", "unsupported predicate syntax"),
    ("B36", "Checked", "minimum < minimum + 1", None),
    ("B37", "Checked", f"minimum <= {MIN128}", None),
    ("B38", "Checked", f"maximum >= {MAX128}", None),
    ("B39", "Checked", "minimum != 0", None),
    ("B40", "Checked", "minimum < maximum", None),
    ("B41", "Checked", "9223372036854775808 == 9223372036854775808", None),
    ("B42", "Checked", "-9223372036854775809 < 0", None),
    ("B43", "Violation", f"minimum == {MAX128}", "observed contract violation"),
    ("B44", "Violation", "maximum == 0", "observed contract violation"),
    ("B45", "Rejected", "0x7fffffff == 0", "unsupported predicate syntax"),
    ("B46", "Rejected", "170_141 == 0", "unsupported predicate syntax"),
    ("B47", "Rejected", "1e3 == 0", "unsupported predicate syntax"),
]

I128_MIN, I128_MAX = int(MIN128), int(MAX128)

# Facts-side rows F01-F05 (predicate `minimum == <min>`).
TABLE_F = [
    ("F01", {"minimum": I128_MIN}, "Checked", None),
    ("F02", {"minimum": I128_MIN + 1}, "Violation", "observed contract violation"),
    ("F03", {"minimum": I128_MAX}, "Violation", "observed contract violation"),
    ("F04", {"minimum": 0}, "Violation", "observed contract violation"),
    # V06's table renders the name in Markdown code; the message has no backticks.
    ("F05", {}, "Rejected", "missing observation: minimum"),
]


def v06_observation_rows() -> list[dict]:
    rows = []
    extrema = {"minimum": str(I128_MIN), "maximum": str(I128_MAX)}
    for ident, outcome, predicate, fragment in TABLE_B:
        recorded = {"outcome": outcome}
        if fragment:
            recorded["message_fragment"] = fragment
        rows.append(
            {
                "id": ident,
                "kind": "observation",
                "label": "Table B, route (b) i128 observation predicate",
                "predicate": predicate,
                "facts": extrema,
                "recorded": recorded,
            }
        )
    for ident, facts, outcome, fragment in TABLE_F:
        recorded = {"outcome": outcome}
        if fragment:
            recorded["message_fragment"] = fragment
        rows.append(
            {
                "id": ident,
                "kind": "observation",
                "label": "Table B, supplied-fact boundary",
                "predicate": f"minimum == {MIN128}",
                "facts": {k: str(v) for k, v in facts.items()},
                "recorded": recorded,
            }
        )
    assert len(rows) == 52
    return rows


# ---------------------------------------------------------------- drift text

Q015 = (
    "the `#import std.concurrency;` requirement (rule 14, Q015) now refuses "
    "concurrency syntax in a file without the import before name resolution, "
    "so the probe stops at Q015 and no longer reaches the property it was "
    "written for; the `+import` row replays it with that one line added"
)
D01_SPAN = (
    "card D01 (W06): the unconditional declaration check reports the offending "
    "declaration's own span instead of 0..0 (V04-F1), and parse failures report "
    "the caller's byte offsets (V04-F2)"
)
D01_FILE = "card D01 (W06): byte 0 of a non-first input file is attributed to that file (V07-D01)"
SCALAR_R3 = (
    "card W48-QR-SCALAR-TYPES-R3: every `extern fn` declaration is read against "
    "the C04.1 ABI vocabulary, so the never-called `quant<…>` parameter is "
    "refused at Q020 after the index elaboration admits it; recorded beside the "
    "frozen report in docs/reports/remaining-v04/CORRECTIONS.md"
)

DRIFT: dict[tuple[str, str], str] = {}


def drift(matrix: str, ids: list[str], text: str) -> None:
    for ident in ids:
        DRIFT[(matrix, ident)] = text


drift("V04", ["3", "4", "11", "12", "14", "16", "18", "19", "21", "22", "23", "25"], D01_SPAN)
drift("V04", ["26", "27"], D01_SPAN + "; the cross-file offender is now blamed on its own file")
drift("V04", ["8", "10"], SCALAR_R3)
drift("V07", sorted(MASKED), Q015)
drift("V07", ["d01"], D01_FILE)
drift("V06-CLI", [i for i, *_ in TABLE_A3] + [i for i, *_ in TASK_EMIT], Q015)
drift(
    "V06-CLI",
    ["A10", "A11", "A25"],
    "card 93a95f4c9 (source.scalar-calls.v1, bounded pure scalar calls with checked "
    "arithmetic): a parenthesised, negated or added in-range constant is now an "
    "admitted checked expression, so these returns are accepted; A23 and A24, whose "
    "arithmetic leaves i32, still refuse",
)
drift(
    "V06-OBS",
    ["B47"],
    "card W48-QR-FLOATING-POINT (921ca2b0c): `1e3` now lexes as one exponent float "
    "token, so the predicate parser refuses it as an unsupported term rather than as "
    "trailing syntax; the outcome stays Rejected",
)
drift(
    "V07",
    ["a10e"],
    "harness substitution, not a tree change: V07 ran a really packaged qcore.libevent "
    "provider, while this replay selects a verified stand-in package that check and emit "
    "never launch; the verify scope does launch it, so its spawn failure (QP006, text "
    "host-dependent and cut) replaces the real provider's QP016. Code, span and refusal "
    "are unchanged",
)
drift(
    "V07-IMPORT",
    ["c01+import"],
    "harness line shift: the marker refusal is spanned at the file start (1:1), which "
    "the added import line now occupies, so subtracting the one added line does not apply",
)
drift(
    "V07-IMPORT",
    ["c08+import"],
    "cards 78c565cfb and 089b6d175 (native threaded emission on macOS, self-contained "
    "Windows C11 threads): the accepted profile line now names Linux/macOS/Windows threads",
)
drift("V07-IMPORT", ["d02+import"], D01_FILE)

# Integration batch conf1: rows moved by the sibling cards CONF-04 and CONF-05,
# measured on the merged tip (each card was measured alone).
CONF04_ALL_AXES = (
    "card CONF-04 (CONF-R05-ALL-AXIS-ERRORS): the unconditional declaration "
    "check reports every invalid axis or dimension declaration at its own span, "
    "not only the first, so the second unknown dimension `M2` (1:28) now adds a "
    "second Q016; the first diagnostic and the refusal are unchanged"
)
CONF05_Q021 = (
    "card CONF-Q020-Q021-SPLIT (CONF-05): every inline source `contract { … }` "
    "block, the empty one included, refuses at Q021 on every route through one "
    "driver gate before the route lowers, so the task route's Q020 at the "
    "function (column 1) becomes Q021 at the contract clause, or at the block "
    "for an empty one; still a refusal"
)
drift("V04", ["20"], CONF04_ALL_AXES)
drift(
    "V07",
    ["a07"],
    "card CONF-Q020-Q021-SPLIT (CONF-05): every inline source `contract { … }` "
    "block, the empty one included, refuses at Q021 on every route, so this "
    "empty-contract control, admitted on the sequential route when V07 ran, now "
    "refuses at Q021 at the block (the refusing direction)",
)
drift("V07-IMPORT", ["c05+import", "c06+import", "c07+import", "a09b+import", "a10c+import"], CONF05_Q021)
drift("V07-IMPORT", ["a15+import"], D01_FILE + "; then " + CONF05_Q021)
VALUE_EXPRESSIONS = (
    "card W48-QR-VALUE-STATEMENT-EXPRESSIONS (4ac353298): a task value statement "
    "now reads a nested expression, so "
)
drift(
    "V06-IMPORT",
    ["T19+import"],
    VALUE_EXPRESSIONS + "this negated constant is evaluated and refused at Q020 for "
    "overflowing i32; still a refusal",
)
drift(
    "V06-IMPORT",
    ["T20+import"],
    VALUE_EXPRESSIONS + "`-(-1)` is evaluated to 1 and the program is accepted",
)


def load_observed(directory: Path | None) -> dict[tuple[str, str], dict]:
    observed = {}
    if directory is None:
        return observed
    for path in directory.glob("*.json"):
        for entry in json.loads(path.read_text()):
            observed[(path.stem, entry["id"])] = entry["current"]
    return observed


def reproduces(row: dict, current: dict) -> bool:
    recorded = row["recorded"]
    if "exit" in recorded and current.get("exit") != recorded["exit"]:
        return False
    if "diagnostics" in recorded:
        offsets = {stem(f["name"]): f.get("line_offset", 0) for f in row.get("files", [])}
        projected = [
            f"{stem(d['file'])}:{d['line'] - offsets.get(stem(d['file']), 0)}:{d['column']}: {d['code']}: {d['message']}"
            for d in current.get("diagnostics") or []
        ]
        if projected != recorded["diagnostics"]:
            return False
    if "first_code" in recorded:
        diagnostics = current.get("diagnostics") or []
        if not diagnostics or diagnostics[0]["code"] != recorded["first_code"]:
            return False
    if "stdout" in recorded and current.get("stdout") != recorded["stdout"]:
        return False
    if "emitted" in recorded and recorded["emitted"] not in (current.get("emitted") or ""):
        return False
    if "outcome" in recorded and current.get("outcome") != recorded["outcome"]:
        return False
    if "message_fragment" in recorded and recorded["message_fragment"] not in (
        current.get("message") or ""
    ):
        return False
    return True


MATRICES = [
    ("V04", ["R05"], "docs/reports/remaining-v04/README.md", v04_rows),
    ("V05", ["R06"], "docs/reports/remaining-v05/README.md", v05_rows),
    ("V06-CLI", ["R07"], "docs/reports/remaining-v06/README.md", v06_cli_rows),
    ("V06-IMPORT", ["R07"], "docs/reports/remaining-v06/README.md", lambda: task_rows(True)),
    ("V06-OBS", ["R07"], "docs/reports/remaining-v06/README.md", v06_observation_rows),
    ("V07", ["R09"], "docs/reports/remaining-v07/README.md", v07_rows),
    ("V07-IMPORT", ["R09"], "docs/reports/remaining-v07/README.md", lambda: v07_import_rows(v07_rows())),
    ("D01", ["W06"], "docs/reports/remaining-d01/README.md", d01_rows),
]


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--observed", type=Path)
    parser.add_argument("--check", action="store_true", help="write nothing; exit 1 if stale")
    parser.add_argument(
        "--bootstrap", action="store_true", help="write rows without pinned outcomes (first run)"
    )
    args = parser.parse_args()
    observed = load_observed(args.observed)
    previous = {}
    if OUT.exists():
        for matrix in json.loads(OUT.read_text())["matrices"]:
            for row in matrix["rows"]:
                previous[(matrix["id"], row["id"])] = row.get("current")
    problems = []
    matrices = []
    for ident, requirement_rows, source, build in MATRICES:
        rows = build()
        for row in rows:
            key = (ident, row["id"])
            current = observed.get(key, previous.get(key))
            if current is None:
                if not args.bootstrap:
                    problems.append(f"{ident} {row['id']}: no observed outcome")
                row["current"] = None
                row["drift"] = None
                continue
            row["current"] = current
            moved = not reproduces(row, current)
            text = DRIFT.get(key)
            if moved and text is None:
                problems.append(f"{ident} {row['id']}: moved without attribution: {current}")
            if not moved and text is not None:
                problems.append(f"{ident} {row['id']}: attributed but not moved")
            row["drift"] = text if moved else None
        matrices.append(
            {"id": ident, "requirement_rows": requirement_rows, "source_report": source, "rows": rows}
        )
    if problems:
        print("\n".join(problems), file=sys.stderr)
        return 1
    document = {
        "schema": "quirin-conformance-probes/1",
        "card": "CONF-01",
        "tracker": "CONF-PROBE-MATRICES-GATED",
        "generator": "docs/reports/conf-01-conf-probe-matrices-gated/scripts/build_probe_manifest.py",
        "tests": [
            "crates/qcorec/tests/conformance_probe_matrices.rs",
            "crates/qcore-c-gateway/tests/o00_gateway_probe_replay.rs (O00, inline)",
        ],
        "matrices": matrices,
    }
    text = json.dumps(document, indent=1, ensure_ascii=False) + "\n"
    if args.check:
        if not OUT.exists() or OUT.read_text() != text:
            print(f"{OUT} is stale", file=sys.stderr)
            return 1
        return 0
    OUT.write_text(text)
    moved = sum(1 for m in matrices for r in m["rows"] if r["drift"])
    total = sum(len(m["rows"]) for m in matrices)
    print(f"wrote {OUT.relative_to(ROOT)}: {total} rows, {moved} attributed drifts")
    return 0


if __name__ == "__main__":
    sys.exit(main())
