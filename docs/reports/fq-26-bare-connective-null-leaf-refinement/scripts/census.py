#!/usr/bin/env python3
"""Card FQ-26 census: every call-free `if` connective with a pointer-test leaf
in the analysed function bodies of a run, read from each unit's own
preprocessed text.

The preprocessing, identity check, tokenizer and function finder are
BUILTIN-EXPECT-NULL-TEST's `census.py` (imported from its archived report,
unchanged): each unit is preprocessed with the gateway's own arguments, the
`-P` bytes are checked against the report's `preprocessed_source_sha256`, and
the marked text keeps every token's original file and line.

A site is the controlling expression of an `if` inside a main-file function
definition that is
* call-free: no `NAME (` outside `sizeof`/`_Alignof`/keywords (so a
  `__builtin_expect` wrapper, a call, is not a site: rule 5h reads it);
* pure: no assignment, `++`, `--` or comma;
* a connective: after outer parentheses and leading `!`, a top-level `&&`,
  `||` or `?`;
* with at least one leaf (after `!` and parentheses) that is a place
  (`p`, `s->f`) or a place compared by `==`/`!=` with a null spelling.
A lexical place leaf may be an integer; the analyser decides which leaves are
pointer null tests. Per site the census records each route report's status
and diagnostics on the site's line in its function (`--base`, `--tip`).

Read-only over its inputs; writes one JSON file. Usage:

    python3 -I census.py --out census.json --base BASE.json [--tip TIP.json]
"""

from __future__ import annotations

import argparse
import collections
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ARCHIVED = os.path.join(
    HERE, "..", "..", "archive", "language-and-tooling", "builtin-expect-null-test", "scripts", "census.py"
)
spec = importlib.util.spec_from_file_location("builtin_expect_census", ARCHIVED)
bec = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bec)

IMPURE = {"=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "++", "--", ","}


def leaves(texts):
    """The Boolean leaves of a controlling expression (`&&`, `||`, `!`, `?:`)."""
    texts = bec.strip(texts)
    while texts and texts[0] == "!":
        texts = bec.strip(texts[1:])
    question = bec.top_level(texts, {"?"})
    if question is not None:
        depth, pending, colon = 0, 0, None
        for index in range(question + 1, len(texts)):
            text = texts[index]
            if text in ("(", "[", "{"):
                depth += 1
            elif text in (")", "]", "}"):
                depth -= 1
            elif depth == 0 and text == "?":
                pending += 1
            elif depth == 0 and text == ":":
                if pending == 0:
                    colon = index
                    break
                pending -= 1
        if colon is None:
            return [texts]
        return leaves(texts[:question]) + leaves(texts[question + 1 : colon]) + leaves(texts[colon + 1 :])
    for operator in ("||", "&&"):
        if bec.top_level(texts, {operator}) is not None:
            return [leaf for part in bec.split_top(texts, operator) for leaf in leaves(part)]
    return [texts]


def connective(texts):
    texts = bec.strip(texts)
    while texts and texts[0] == "!":
        texts = bec.strip(texts[1:])
    return bec.top_level(texts, {"&&", "||", "?"}) is not None


def pointer_test(leaf):
    leaf = bec.strip(leaf)
    while leaf and leaf[0] == "!":
        leaf = bec.strip(leaf[1:])
    if bec.is_place(leaf):
        return True
    comparison = bec.top_level(leaf, {"==", "!="})
    if comparison is None:
        return False
    left, right = leaf[:comparison], leaf[comparison + 1 :]
    return (bec.is_null(left) and bec.is_place(right)) or (bec.is_null(right) and bec.is_place(left))


def report_index(path):
    if not path:
        return {}
    data = json.load(open(path))
    return {unit["file"]: bec.diagnostics_index(unit) for unit in data["units"]}


def at_line(index, unit, function, line):
    by_function = index.get(unit)
    if by_function is None:
        return None
    if function not in by_function:
        return {"status": "function-not-projected", "diagnostics": []}
    status, rows = by_function[function]
    return {
        "status": status,
        "diagnostics": [f"{c}: {d}" for (l, c, d) in rows if l == str(line)],
    }


def census_unit(unit, configuration, base, tip):
    arguments, directory, spelled = bec.configured_arguments(configuration)
    plain = bec.preprocess(arguments, directory, spelled, plain=True)
    import hashlib

    identity = hashlib.sha256(plain).hexdigest()
    expected = configuration.get("preprocessed_source_sha256")
    identity_status = "unrecorded" if expected is None else ("equal" if identity == expected else "DIFFERENT")
    marked = bec.preprocess(arguments, directory, spelled, plain=False).decode(errors="replace")
    tokens = bec.tokenize(marked)
    main_file = os.path.normpath(os.path.join(directory, spelled))
    files = {t[1] for t in tokens}
    main = next((f for f in files if os.path.normpath(os.path.join(directory, f)) == main_file), spelled)
    texts = [t[0] for t in tokens]
    rows = []
    shapes = collections.Counter()
    for name, start, end in bec.functions(tokens, main):
        for index in range(start, end):
            if texts[index] != "if" or texts[index + 1] != "(":
                continue
            close = bec.matching(texts, index + 1)
            condition = texts[index + 2 : close]
            if not connective(condition):
                shapes["not-a-connective"] += 1
                continue
            if bec.has_call(condition):
                shapes["call-bearing-connective"] += 1
                continue
            if any(text in IMPURE for text in condition):
                shapes["impure-connective"] += 1
                continue
            parts = leaves(condition)
            tests = [leaf for leaf in parts if pointer_test(leaf)]
            if not tests:
                shapes["call-free-connective-no-pointer-test-leaf"] += 1
                continue
            shapes["site"] += 1
            line = tokens[index][2]
            rows.append(
                {
                    "unit": unit["file"],
                    "function": name,
                    "origin": f"{unit['file']}:{line}",
                    "condition": " ".join(condition),
                    "leaves": len(parts),
                    "pointer_test_leaves": len(tests),
                    "base": at_line(base, unit["file"], name, line),
                    "tip": at_line(tip, unit["file"], name, line),
                }
            )
    return identity_status, rows, shapes


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--base", required=True, help="the base route report (units carry compile_configuration)")
    parser.add_argument("--tip", help="the tip route report")
    options = parser.parse_args()
    base = report_index(options.base)
    tip = report_index(options.tip)
    report = json.load(open(options.base))
    rows, units = [], []
    shapes = collections.Counter()
    for unit in report["units"]:
        configuration = unit.get("compile_configuration")
        if configuration:
            configuration = configuration.get("compile_task_identity", configuration)
        if not configuration or "dialect" not in configuration:
            units.append({"unit": unit["file"], "identity": "no-compile-task-identity"})
            continue
        try:
            identity, found, counted = census_unit(unit, configuration, base, tip)
        except RuntimeError as error:
            units.append({"unit": unit["file"], "identity": f"preprocess-failed: {error}"})
            continue
        units.append({"unit": unit["file"], "identity": identity, "sites": len(found)})
        rows.extend(found)
        shapes.update(counted)

    def changed(row):
        if row["tip"] is None:
            return "no-tip"
        return "same" if row["base"] == row["tip"] else "changed"

    summary = {
        "connective_shapes": dict(sorted(shapes.items())),
        "sites": len(rows),
        "units_with_a_site": len({r["unit"] for r in rows}),
        "unit_identity": dict(collections.Counter(u["identity"].split(":")[0] for u in units)),
        "site_line_base_to_tip": dict(collections.Counter(changed(r) for r in rows)),
    }
    json.dump(
        {"schema": "fq-26-bare-connective-census/1", "summary": summary, "units": units, "sites": rows},
        open(options.out, "w"),
        indent=1,
    )
    print(json.dumps(summary, indent=1))
    return 0


if __name__ == "__main__":
    sys.exit(main())
