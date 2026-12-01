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

"""Call-boundary acceptance comparison (skeleton; card
CALL-BOUNDARY-RELATION-DESIGN).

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
failure.
"""

import argparse
import collections
import json
import sys

MANIFEST_SCHEMA = "quirin-call-boundary-acceptance/1"
RESULT_SCHEMA = "quirin-call-boundary-acceptance-result/1"
KINDS = ("positive", "invalid-control", "abstention")
STATUSES = ("Safe", "Pending", "Unknown", "Unsafe")
CASE_KEYS = {"id", "case", "kind", "row", "reason", "postconditions", "assumptions"}
GROUP_KEYS = {"id", "members"}
MEMBER_KEYS = {"case", "callee", "formal_map"}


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
    for unit in data["units"]:
        seen = collections.Counter()
        for function in unit.get("functions") or []:
            seen[function["function"]] += 1
            status = function.get("status")
            if status not in STATUSES:
                raise InputError(f"{name}: {unit.get('file')}:{function['function']} has status {status!r}")
            rows[(unit["file"], function["function"], seen[function["function"]])] = function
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
    result["failures"] = failures
    return result, (1 if failures else 0)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--manifest", required=True)
    parser.add_argument("--base", required=True)
    parser.add_argument("--tip", required=True)
    args = parser.parse_args(argv)
    try:
        loaded = []
        for path in (args.manifest, args.base, args.tip):
            with open(path, encoding="utf-8") as handle:
                loaded.append(json.load(handle))
        result, code = compare(*loaded)
    except (OSError, ValueError, KeyError, TypeError, InputError) as error:
        print(f"call_boundary_acceptance: {error}", file=sys.stderr)
        return 2
    print(json.dumps(result, indent=2, sort_keys=True))
    return code


if __name__ == "__main__":
    sys.exit(main())
