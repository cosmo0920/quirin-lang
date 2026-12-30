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

"""Call-boundary acceptance comparison (card CALL-BOUNDARY-RELATION-DESIGN;
fixtures, recorder and extractor by card CALL-BOUNDARY-ACCEPTANCE-HARNESS).

The specification is `docs/development/call-boundary-relation.md`,
"Acceptance harness". This script compares two audit reports of one profile
at one source revision (BASE and TIP, the shape `quirin-audit current` writes:
`units[].file`, `units[].functions[]` with `function`, `status`,
`diagnostics`, and optionally `rule_obligations`, `contract_dependencies` and
`call_boundaries`) against a manifest of acceptance cases
(`quirin-call-boundary-acceptance/1`), and prints one JSON result
(`quirin-call-boundary-acceptance-result/1`).

No analyser route writes `call_boundaries` yet (follow-up
CALL-BOUNDARY-ACCOUNT-RECORD). Until one does, every postcondition and every
wrapper-equivalence group reads `unavailable`, never matched or equivalent.

Exit 0: no false Safe on an invalid control, no lost assumption, every
manifest row present in both reports, and both reports state the manifest's
source revision. Exit 1: any of those fails. Exit 2: unreadable or
ill-formed input. A positive case that is not Safe is a measurement, not a
failure. Every case row the tip reports `Unknown` or `Pending` is listed
under `unresolved` with its leaves.

Two subcommands produce the reports it compares (card
CALL-BOUNDARY-ACCEPTANCE-HARNESS):

* `record --quirin-audit BIN --manifest M --out REPORT --work DIR` runs
  `BIN contracts` over every case directory M's rows name
  (`fixtures/<case>/`, beside M, each with a `route.json`:
  `{"providers": [...]}` and/or `{"contract_manifest": "FILE"}`), with M's
  directory as the source root, and writes one compact report whose
  `source_revision` is `fixtures_revision` of M's `fixtures/`, a digest of
  every fixture file, so a report is bound to the fixture bytes it was taken
  from; M must name the same digest.
* `extract --report FULL --manifest M --out REPORT` keeps, from a full
  `quirin-audit current` report, every row of each unit a manifest case
  names whose function a case names (all its occurrences, so occurrence
  numbers are unchanged), with the report's own `source_revision`, and the
  full report's SHA-256.
"""

import argparse
import collections
import hashlib
import json
import subprocess
import sys
from pathlib import Path

MANIFEST_SCHEMA = "quirin-call-boundary-acceptance/1"
RESULT_SCHEMA = "quirin-call-boundary-acceptance-result/1"
KINDS = ("positive", "invalid-control", "abstention")
STATUSES = ("Safe", "Pending", "Unknown", "Unsafe")
CASE_KEYS = {"id", "case", "kind", "row", "reason", "postconditions", "assumptions"}
GROUP_KEYS = {"id", "members"}
MEMBER_KEYS = {"case", "callee", "formal_map"}
COMPACT_SCHEMA = "quirin-call-boundary-acceptance-report/1"
ROW_KEYS = ("rule_obligations", "contract_dependencies", "null_premises", "call_boundaries")
ACCOUNTS_ABSENT = (
    "unavailable: no row of either report carries `call_boundaries`; no analyser "
    "route writes it until CALL-BOUNDARY-ACCOUNT-RECORD, so postconditions and "
    "wrapper equivalence are not measured, never matched"
)


class InputError(Exception):
    pass


def _row_key(row):
    if not isinstance(row, dict) or set(row) != {"file", "function", "occurrence"}:
        raise InputError(f"row must be {{file, function, occurrence}}: {row!r}")
    if not isinstance(row["occurrence"], int) or row["occurrence"] < 1:
        raise InputError(f"occurrence must be a positive integer: {row!r}")
    return (row["file"], row["function"], row["occurrence"])


def load_manifest(data):
    if not isinstance(data, dict):
        raise InputError("manifest must be an object")
    expected = {"schema", "profile", "source_revision", "cases", "equivalence_groups"}
    if set(data) != expected:
        raise InputError(f"manifest keys must be exactly {sorted(expected)}")
    if data["schema"] != MANIFEST_SCHEMA:
        raise InputError(f"manifest schema must be {MANIFEST_SCHEMA}")
    for key in ("profile", "source_revision"):
        if not isinstance(data[key], str) or not data[key]:
            raise InputError(f"manifest {key} must be a non-empty string")
    cases = {}
    for case in data["cases"]:
        if not isinstance(case, dict) or not {"id", "case", "kind", "row"} <= set(case) or not set(case) <= CASE_KEYS:
            raise InputError(f"case keys must be {sorted(CASE_KEYS)} with id, case, kind, row: {case!r}")
        if case["kind"] not in KINDS:
            raise InputError(f"case {case['id']}: kind must be one of {KINDS}")
        if case["id"] in cases:
            raise InputError(f"duplicate case id {case['id']}")
        _row_key(case["row"])
        for post in case.get("postconditions", []):
            if not isinstance(post, dict) or not {"callee", "class", "duties"} <= set(post):
                raise InputError(f"case {case['id']}: a postcondition needs callee, class, duties")
        cases[case["id"]] = case
    for group in data["equivalence_groups"]:
        if not isinstance(group, dict) or set(group) != GROUP_KEYS or len(group["members"]) < 2:
            raise InputError(f"an equivalence group is {{id, members}} with at least two members: {group!r}")
        for member in group["members"]:
            if not isinstance(member, dict) or set(member) != MEMBER_KEYS:
                raise InputError(f"group {group['id']}: a member is exactly {sorted(MEMBER_KEYS)}")
            if member["case"] not in cases:
                raise InputError(f"group {group['id']}: unknown case {member['case']}")
    return data, cases


def load_report(data, name):
    if not isinstance(data, dict) or not isinstance(data.get("units"), list):
        raise InputError(f"{name} report has no units list")
    revision = data.get("source_revision", data.get("fluent_bit_revision"))
    rows = {}
    # Card CALL-BOUNDARY-ACCEPTANCE-HARNESS: a file compiled by two compile
    # tasks is two units of one report (fluent-bit-system's `src/flb_task.c`),
    # so the occurrence counts a function's rows of that file in report
    # order across every unit, and no row overwrites another.
    seen = collections.Counter()
    for unit in data["units"]:
        for function in unit.get("functions") or []:
            seen[(unit["file"], function["function"])] += 1
            status = function.get("status")
            if status not in STATUSES:
                raise InputError(f"{name}: {unit.get('file')}:{function['function']} has status {status!r}")
            rows[(unit["file"], function["function"], seen[(unit["file"], function["function"])])] = function
    return revision, rows


def premises(row):
    carried = (row or {}).get("rule_obligations") or {}
    names = {f"rule:{item['rule']}:{item['name']}" for item in carried.get("premises", [])}
    deps = (row or {}).get("contract_dependencies") or {}
    names |= {f"declaration:{name}" for name in deps.get("declarations", [])}
    names |= {f"null:{name}" for name in (row or {}).get("null_premises", []) or []}
    return names


def _exits(row, callee, line=None):
    """The exits of every account of `callee` in `row`, or None when the row
    carries no accounts at all (unavailable, never empty)."""
    accounts = (row or {}).get("call_boundaries")
    if accounts is None:
        return None
    found = []
    for account in accounts:
        if account.get("callee") == callee and (line is None or account.get("line") == line):
            found.append(account.get("exits", []))
    return found


def match_postcondition(row, post):
    accounts = _exits(row, post["callee"], post.get("line"))
    if accounts is None:
        return "unavailable"
    for exits in accounts:
        for exit_ in exits:
            if exit_.get("class") != post["class"]:
                continue
            if exit_.get("duties") != post["duties"]:
                continue
            if "result" in post and exit_.get("result") != post["result"]:
                continue
            return "matched"
    return "unmatched"


def canonical_account(row, callee, formal_map):
    accounts = _exits(row, callee)
    if accounts is None:
        return None
    canonical = []
    for exits in accounts:
        for exit_ in exits:
            duties = {formal_map.get(formal, f"?{formal}"): duty for formal, duty in (exit_.get("duties") or {}).items()}
            canonical.append(json.dumps({"class": exit_.get("class"), "result": exit_.get("result"), "duties": duties}, sort_keys=True))
    return sorted(canonical)


def _leaf(diagnostic):
    category = diagnostic.get("category")
    text = diagnostic.get("description", "")
    return f"{category}: {text}" if category else text


def compare(manifest, base, tip):
    manifest, cases = load_manifest(manifest)
    base_revision, base_rows = load_report(base, "base")
    tip_revision, tip_rows = load_report(tip, "tip")
    failures = []
    for name, revision in (("base", base_revision), ("tip", tip_revision)):
        if revision != manifest["source_revision"]:
            failures.append(f"{name} report source revision {revision!r} is not the manifest's {manifest['source_revision']!r}")

    result = {
        "schema": RESULT_SCHEMA,
        "profile": manifest["profile"],
        "source_revision": manifest["source_revision"],
        "cases": [],
        "postconditions": collections.Counter(),
        "assumptions": collections.Counter(),
        "invalid_controls": {"total": 0, "false_safe": []},
        "abstentions": {"correct": 0, "incorrect": []},
        "positives": {"safe": 0, "not_safe": []},
        "transitions": collections.Counter(),
        "equivalence": [],
        "unresolved": [],
    }
    for case_id, case in cases.items():
        key = _row_key(case["row"])
        before, after = base_rows.get(key), tip_rows.get(key)
        record = {"id": case_id, "case": case["case"], "kind": case["kind"]}
        if before is None or after is None:
            failures.append(f"case {case_id}: row {key} missing from {'base' if before is None else 'tip'}")
            record["missing"] = True
            result["cases"].append(record)
            continue
        status = after["status"]
        record["move"] = f"{before['status']} -> {status}"
        if status in ("Unknown", "Pending"):
            result["unresolved"].append({
                "id": case_id, "kind": case["kind"], "status": status,
                "reasons": sorted({_leaf(d) for d in after.get("diagnostics", [])}),
            })
        result["transitions"][record["move"]] += 1
        if case["kind"] == "invalid-control":
            result["invalid_controls"]["total"] += 1
            if status == "Safe":
                result["invalid_controls"]["false_safe"].append(case_id)
                failures.append(f"case {case_id}: invalid control is Safe")
        elif case["kind"] == "abstention":
            reason = case.get("reason")
            texts = [d.get("description", "") for d in after.get("diagnostics", [])]
            if status in ("Unknown", "Pending") and (reason is None or any(reason in t for t in texts)):
                result["abstentions"]["correct"] += 1
            else:
                result["abstentions"]["incorrect"].append(case_id)
        else:
            if status == "Safe":
                result["positives"]["safe"] += 1
            else:
                result["positives"]["not_safe"].append(case_id)
        posts = [match_postcondition(after, post) for post in case.get("postconditions", [])]
        record["postconditions"] = posts
        result["postconditions"].update(posts)
        if status == "Safe":
            carried = premises(after)
            required = set(case.get("assumptions", []))
            if before["status"] == "Safe":
                required |= premises(before)
            lost = sorted(required - carried)
            record["lost_assumptions"] = lost
            result["assumptions"]["preserved"] += len(required) - len(lost)
            result["assumptions"]["lost"] += len(lost)
            if lost:
                failures.append(f"case {case_id}: Safe row lost {lost}")
        result["cases"].append(record)

    for group in manifest["equivalence_groups"]:
        statuses, accounts, carried = set(), [], []
        for member in group["members"]:
            row = tip_rows.get(_row_key(cases[member["case"]]["row"]))
            statuses.add(row["status"] if row else "absent")
            accounts.append(canonical_account(row, member["callee"], member["formal_map"]))
            carried.append(premises(row))
        reasons = []
        if len(statuses) > 1:
            reasons.append(f"statuses differ: {sorted(statuses)}")
        union = set().union(*carried)
        for member, has in zip(group["members"], carried):
            if union - has:
                reasons.append(f"{member['case']} drops {sorted(union - has)}")
        if any(account is None for account in accounts):
            verdict = "unavailable"
        elif any(account != accounts[0] for account in accounts):
            verdict = "differs"
            reasons.append("identity-level duties differ")
        else:
            verdict = "differs" if reasons else "equivalent"
        result["equivalence"].append({"id": group["id"], "result": verdict, "reasons": reasons})

    for key in ("postconditions", "assumptions", "transitions"):
        result[key] = dict(sorted(result[key].items()))
    if not any("call_boundaries" in row for rows in (base_rows, tip_rows) for row in rows.values()):
        result["accounts"] = ACCOUNTS_ABSENT
    result["failures"] = failures
    return result, (1 if failures else 0)


def _checkout_bytes(data, *, windows=None):
    """Apply the shared checkout-digest rule (`qcore_schemas::digest`):
    raw bytes on every host; only on Windows (`sys.platform == 'win32'`)
    remove each CR that immediately precedes an LF."""
    is_windows = (sys.platform == "win32") if windows is None else bool(windows)
    return data.replace(b"\r\n", b"\n") if is_windows else data


def fixtures_revision(root, *, windows=None):
    """`fixtures-sha256:` and the SHA-256 of every file under `root`, each
    as its POSIX path relative to `root`, a NUL and the SHA-256 of its bytes
    under the shared checkout-digest rule (raw bytes on every host; only on
    Windows is each CR immediately preceding LF removed), sorted. A changed,
    added or removed fixture byte changes it; on Windows only, Git's CRLF
    checkout translation of pinned LF text does not."""
    root = Path(root)
    digest = hashlib.sha256()
    files = {p.relative_to(root).as_posix(): p for p in root.rglob("*")
             if p.is_file() and "__pycache__" not in p.parts}
    for relative, path in sorted(files.items()):
        content = hashlib.sha256(_checkout_bytes(path.read_bytes(), windows=windows)).hexdigest()
        digest.update(f"{relative}\0{content}\n".encode())
    return "fixtures-sha256:" + digest.hexdigest()


def compact_row(function):
    """The fields the comparison reads, and nothing else."""
    out = {"function": function["function"], "status": function["status"],
           "diagnostics": [{key: d[key] for key in ("category", "description", "origin") if key in d}
                           for d in function.get("diagnostics", [])]}
    for key in ROW_KEYS:
        if key in function:
            value = function[key]
            if key == "contract_dependencies":
                value = {"declarations": value.get("declarations", [])}
            out[key] = value
    return out


def _sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


REPOSITORY = Path(__file__).resolve().parents[1]


def record(binary, manifest_path, work, jobs=4):
    """Run `BIN contracts` over each case directory a fixture manifest's rows
    name (`fixtures/<case>/<variant>.c`, relative to the manifest's own
    directory, which is the route's source root) and merge the rows."""
    manifest_path = Path(manifest_path).resolve()
    manifest, cases = load_manifest(json.loads(manifest_path.read_text(encoding="utf-8")))
    root, work = manifest_path.parent, Path(work)
    work.mkdir(parents=True, exist_ok=True)
    fixtures = root / "fixtures"
    revision = fixtures_revision(fixtures)
    if revision != manifest["source_revision"]:
        raise InputError(f"the manifest names {manifest['source_revision']}, the fixtures are {revision}")
    units, evidence, routes = [], set(), {}
    for directory in sorted({Path(case["row"]["file"]).parent.as_posix() for case in cases.values()}):
        case_dir = root / directory
        if case_dir.parent != fixtures:
            raise InputError(f"{directory}: a fixture row is fixtures/<case>/<variant>.c")
        route = json.loads((case_dir / "route.json").read_text(encoding="utf-8"))
        if not route or not set(route) <= {"providers", "contract_manifest"}:
            raise InputError(f"{case_dir / 'route.json'}: keys are providers and/or contract_manifest")
        out = (work / f"{case_dir.name}.json").resolve()
        log_path = work / f"{case_dir.name}.log"
        argv = [str(binary), "contracts", "--source-root", str(root), str(case_dir),
                "--report", str(out), "--jobs", str(jobs)]
        for provider in route.get("providers", []):
            argv += ["--provider", provider]
        if "contract_manifest" in route:
            argv += ["--contract-manifest", str(case_dir / route["contract_manifest"])]
        with open(log_path, "wb") as log:
            code = subprocess.run(argv, stdout=log, stderr=subprocess.STDOUT, check=False).returncode
        if code != 0:
            raise InputError(f"{directory}: `quirin-audit contracts` exited {code} (log {log_path})")
        report = json.loads(out.read_text(encoding="utf-8"))
        routes[directory] = route
        for unit in report["units"]:
            outcome = (unit.get("assumptions") or {}).get("outcome")
            if outcome != "analysed":
                raise InputError(f"{unit['file']}: not analysed ({outcome}, {unit.get('reason_code')})")
            for function in unit.get("functions") or []:
                version = (function.get("hypothesis_context") or {}).get("evidence_version")
                if version:
                    evidence.add(version)
            units.append({"file": unit["file"],
                          "functions": [compact_row(f) for f in unit.get("functions") or []]})
    if fixtures_revision(fixtures) != revision:
        raise InputError("the fixtures changed during the run")
    return {"schema": COMPACT_SCHEMA, "profile": manifest["profile"], "source_revision": revision,
            # Where the manifest and its fixtures live, relative to the
            # repository: crates/qcore-audit/tests/no_build_cli.rs finds them
            # through this field.
            "acceptance_root": root.relative_to(REPOSITORY).as_posix(),
            "analyser": {"binary_sha256": _sha256_file(binary), "evidence_versions": sorted(evidence),
                         "route": "quirin-audit contracts (no build)", "routes": routes},
            "units": sorted(units, key=lambda unit: unit["file"])}


def extract(full, manifest):
    """The manifest's rows of a full report, occurrence numbers unchanged:
    every function of a named unit whose name a case names, in order."""
    manifest, cases = load_manifest(manifest)
    wanted = collections.defaultdict(set)
    for case in cases.values():
        wanted[case["row"]["file"]].add(case["row"]["function"])
    units = []
    for unit in full.get("units", []):
        names = wanted.get(unit.get("file"))
        if names:
            units.append({"file": unit["file"],
                          "functions": [compact_row(f) for f in unit.get("functions") or []
                                        if f["function"] in names]})
    return {"schema": COMPACT_SCHEMA, "profile": manifest["profile"],
            "source_revision": full.get("source_revision", full.get("fluent_bit_revision")),
            "units": sorted(units, key=lambda unit: unit["file"])}


def markdown(result, manifest):
    """A summary table of one comparison, then every case row."""
    _, cases = load_manifest(manifest)
    controls, positives, abstentions = result["invalid_controls"], result["positives"], result["abstentions"]
    groups = collections.Counter(group["result"] for group in result["equivalence"])
    lines = [f"Profile `{result['profile']}`, source revision `{result['source_revision']}`.", "",
             "| Measure | Value |", "|---|---|",
             f"| Invalid controls | {controls['total']}; false Safe: {len(controls['false_safe'])} |",
             f"| Positives | {positives['safe']} Safe, {len(positives['not_safe'])} below Safe |",
             f"| Abstentions | {abstentions['correct']} correct, {len(abstentions['incorrect'])} incorrect |",
             f"| Preserved assumptions | {result['assumptions'] or 'none required'} |",
             f"| Postconditions | {result['postconditions'] or 'none stated'} |",
             f"| Wrapper equivalence | {dict(sorted(groups.items())) or 'no group'} |",
             f"| Row transitions | {result['transitions']} |",
             f"| Failures | {len(result['failures'])} |"]
    if "accounts" in result:
        lines += ["", f"Accounts: {result['accounts']}."]
    unresolved = {row["id"]: row for row in result["unresolved"]}
    lines += ["", "| Case | Kind | Row | Base -> tip | Leaves (Unknown / Pending rows) |",
              "|---|---|---|---|---|"]
    for entry in result["cases"]:
        case = cases[entry["id"]]
        row = case["row"]
        where = f"`{row['file']}` `{row['function']}`" + (f" #{row['occurrence']}" if row["occurrence"] != 1 else "")
        reasons = "; ".join(unresolved[entry["id"]]["reasons"]) if entry["id"] in unresolved else ""
        lines.append(f"| {entry['id']} | {case['kind']} | {where} | {entry.get('move', 'missing')} | "
                     f"{reasons.replace('|', chr(92) + '|')} |")
    return "\n".join(lines) + "\n"


def _load(path):
    with open(path, encoding="utf-8") as handle:
        return json.load(handle)


def _write(path, data):
    Path(path).write_text(json.dumps(data, indent=1, sort_keys=True) + "\n", encoding="utf-8")


def main(argv=None):
    argv = list(sys.argv[1:] if argv is None else argv)
    try:
        if argv[:1] == ["record"]:
            parser = argparse.ArgumentParser(prog="call_boundary_acceptance.py record")
            parser.add_argument("--quirin-audit", required=True)
            parser.add_argument("--manifest", required=True)
            parser.add_argument("--work", required=True)
            parser.add_argument("--out", required=True)
            parser.add_argument("--jobs", type=int, default=4)
            args = parser.parse_args(argv[1:])
            _write(args.out, record(args.quirin_audit, args.manifest, args.work, args.jobs))
            return 0
        if argv[:1] == ["extract"]:
            parser = argparse.ArgumentParser(prog="call_boundary_acceptance.py extract")
            parser.add_argument("--report", required=True)
            parser.add_argument("--manifest", required=True)
            parser.add_argument("--out", required=True)
            args = parser.parse_args(argv[1:])
            out = extract(_load(args.report), _load(args.manifest))
            out["full_report_sha256"] = _sha256_file(args.report)
            _write(args.out, out)
            return 0
        parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
        parser.add_argument("--manifest", required=True)
        parser.add_argument("--base", required=True)
        parser.add_argument("--tip", required=True)
        parser.add_argument("--markdown", help="also write the summary table to this path")
        args = parser.parse_args(argv)
        manifest = _load(args.manifest)
        result, code = compare(manifest, _load(args.base), _load(args.tip))
        if args.markdown:
            Path(args.markdown).write_text(markdown(result, manifest), encoding="utf-8")
    except (OSError, ValueError, KeyError, TypeError, InputError) as error:
        print(f"call_boundary_acceptance: {error}", file=sys.stderr)
        return 2
    print(json.dumps(result, indent=2, sort_keys=True))
    return code


if __name__ == "__main__":
    sys.exit(main())
