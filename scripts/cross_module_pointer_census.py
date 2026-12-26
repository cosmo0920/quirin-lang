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

"""Cross-module pointer and undefined-symbol census (Card 1: CROSS-MODULE-POINTER-CENSUS).

Scans `quirin-audit` `resource-diagnostics.json` reports (and optional sibling
`resource-diagnostics.invocation.json` metadata) and classifies Unknown-row
diagnostics into the four cross-module kinds defined in
`docs/plans/fragment-linking/README.md`:

  - `external_callee`    : unresolved/uncontracted cross-unit function calls
  - `global_symbol`      : cross-unit global / static-storage / volatile / global-retention symbols
  - `record_field_place` : pointer fields on named structs crossing units (e.g. `T.f` / `->field`)
  - `callback_slot`      : function-pointer / callback slots and callback registries

For each kind, reports:
  - total diagnostic occurrences
  - distinct symbols / places
  - Unknown rows blocked *alone* by a single symbol/place of that kind
    (every diagnostic on the row maps to that exact `(kind, symbol)`)
  - Unknown rows blocked exclusively by that kind (every diagnostic on the row
    maps to `kind`, possibly across >= 1 symbols of that kind)
  - top solo-blocking symbols/places with concrete names and row counts

Pure Python 3 stdlib; read-only census (moves 0 verdicts).
"""
from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import sys
from typing import Any

KINDS = (
    "external_callee",
    "global_symbol",
    "record_field_place",
    "callback_slot",
)

# --- Compiled regexes for diagnostic classification ---

RE_UNCONTRACTED_CALL = re.compile(r"call to uncontracted function `([^`]+)`")
RE_WITHDRAWN_CALL = re.compile(
    r"call to `([^`]+)` whose declared contract was withdrawn"
)
RE_MEMBER_EFFECT_CALL = re.compile(
    r"call to `([^`]+)`, whose summary releases members of an argument, "
    r"outside the caller's member-effect premises \(member-effect-call-refused\)"
)
RE_MEMBER_PATH_HELPER = re.compile(
    r"call to `([^`]+)`: the helper `([^`]+)`'s member invocations are decided "
    r"only over the run's set, which this route does not read \(member-path-helper\)"
)

# global_symbol
RE_STATIC_STORAGE_PUB = re.compile(
    r"publication of a tracked resource into the static-storage object `([^`]+)`"
)
RE_STATIC_THREAD_KEY = re.compile(
    r"finaliser of a thread key held by static storage"
)
RE_RETENTION_IN = re.compile(
    r"call to `([^`]+)` retains `([^`]+)` in `([^`]+)`, "
    r"whose lifetime this body does not decide against it \(retention-undecided\)"
)
RE_VOLATILE_OBJ = re.compile(
    r"custody through the volatile object `([^`]+)` is outside the resource projection"
)

# record_field_place
RE_MEMBER_FORMAL = re.compile(
    r"(?:release of|store of a custody-carrying value into) `([^`]+)`, "
    r"a member of the formal `([^`]+)` "
    r"\(member-(?:release|store)-through-formal\)"
)
RE_RETENTION_OVERWRITE = re.compile(
    r"call to `([^`]+)` overwrites `([^`]+)`, which is not a member path"
)
RE_MEMBER_PATH_UNDECIDED = re.compile(
    r"call to `([^`]+)`: `([^`]+)` does not link one live object the call takes "
    r"\(member-path-undecided\)"
)
RE_PUB_CONTAINER = re.compile(
    r"publication by `([^`]+)` into a container this function does not show outlives it \(`([^`]+)`\)"
)
RE_PUB_UNNAMEABLE = re.compile(
    r"publication by `([^`]+)` of an object the projection cannot name \(`([^`]+)`\)"
)
RE_UNLINK_MISMATCH = re.compile(
    r"unlink by `([^`]+)` of `([^`]+)`, whose list links it through `([^`]+)`, "
    r"while the call unlinks `([^`]+)`"
)
RE_FRAME_INTERIOR_MOVE = re.compile(
    r"frame-interior move-out of untracked `([^`]+)`"
)
RE_DESCRIPTOR_CELL = re.compile(
    r"call to `([^`]+)`: descriptor cell `([^`]+)` is not decided \(descriptor-cell-undecided\)"
)
RE_FIELD_LINK_ESCAPE = re.compile(r"field-link escape:")
RE_LINKED_FIELDS_RELEASE = re.compile(
    r"release of `([^`]+)` through `([^`]+)` with linked fields; sub-field custody is unmodeled"
)
RE_HOLDER_OUTLIVES = re.compile(
    r"a holder retaining `([^`]+)` may outlive this function's frame \(retention-undecided\)"
)

# callback_slot
RE_CALLBACK_MEMBER_OPEN = re.compile(
    r"call to `([^`]+)`: the callbacks stored in `([^`]+)` are not a closed set of functions"
)
RE_CALLBACK_MEMBER_OPEN_RULE = re.compile(
    r"rests on a member-invoking or result-state declaration.*\(callback-member-open"
)
RE_CALLBACK_REGISTRY_HOLDER = re.compile(
    r"call to `([^`]+)`: the registry holder `([^`]+)` is not one this body (?:names|tracks) "
    r"\(callback-registry-undecided\)"
)
RE_CALLBACK_REGISTRY_NO_REG = re.compile(
    r"call to `([^`]+)`: no registration is in force at `([^`]+)` on every path "
    r"\(callback-registry-undecided\)"
)
RE_CALLBACK_REGISTRY_ELEM = re.compile(
    r"call to `([^`]+)`: the registry at `([^`]+)` would take `([^`]+)`"
)
RE_CALLBACK_NAMED = re.compile(
    r"call to `([^`]+)`: callback `([^`]+)` \(from `([^`]+)`\) "
    r"(?:has no contract in force|is not custody-neutral per call|does not decide its own invocations)"
)
RE_CALLBACK_UNDECIDED = re.compile(
    r"call to `([^`]+)`: the callback `([^`]+)` is not a closed set of functions"
)
RE_CALLBACK_WITHDRAWN = re.compile(
    r"call to `([^`]+)`: its body in this unit does not validate the declared callback clause "
    r"\(callback-withdrawn\)"
)
RE_CALLBACK_HANDOFF = re.compile(
    r"call to `([^`]+)`: it hands its parameter \d+ to the callback"
)
RE_CALLBACK_RET_UNTESTED = re.compile(
    r"callback-return-out-result-untested: return value of `([^`]+)`"
)


def normalize_place(expr: str) -> str:
    """Normalize whitespace and leading address-of in printed C place expressions."""
    s = expr.strip()
    s = re.sub(r"\s*-\s*>\s*", "->", s)
    s = re.sub(r"\s*\.\s*", ".", s)
    s = re.sub(r"^&\s*", "", s)
    s = re.sub(r"\s+", " ", s)
    return s


def file_sha256(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def diagnostic_text(diag: dict[str, Any]) -> str:
    pres = diag.get("presentation")
    if isinstance(pres, dict):
        desc = pres.get("description")
        if isinstance(desc, str) and desc:
            return desc
    msg = diag.get("message")
    return msg if isinstance(msg, str) else ""


def classify_diagnostic(
    desc: str,
    caller_unit: str,
    fn_units: dict[str, set[str]],
) -> tuple[str | None, str | None, str]:
    """Return `(kind, symbol, subkind)` for a diagnostic string.

    `kind` is one of `KINDS` or `None` if the diagnostic is not a cross-module
    undefined-symbol / crossing-pointer blocker.
    """
    # 1. callback_slot (check before generic call patterns)
    m = RE_CALLBACK_MEMBER_OPEN.search(desc)
    if m:
        return ("callback_slot", normalize_place(m.group(2)), "callback-member-open")

    if RE_CALLBACK_MEMBER_OPEN_RULE.search(desc):
        return ("callback_slot", "<callback-member-open:rule110>", "callback-member-open-rule110")

    m = RE_CALLBACK_REGISTRY_HOLDER.search(desc)
    if m:
        holder = normalize_place(m.group(2))
        return ("callback_slot", f"registry:{m.group(1)}:{holder}", "callback-registry-undecided")

    m = RE_CALLBACK_REGISTRY_NO_REG.search(desc)
    if m:
        holder = normalize_place(m.group(2))
        return ("callback_slot", f"registry:{m.group(1)}:{holder}", "callback-registry-no-reg")

    m = RE_CALLBACK_REGISTRY_ELEM.search(desc)
    if m:
        holder = normalize_place(m.group(2))
        return ("callback_slot", f"registry:{m.group(1)}:{holder}", "callback-element-custody")

    m = RE_CALLBACK_NAMED.search(desc)
    if m:
        return ("callback_slot", f"callback:{m.group(1)}:{m.group(2)}", "callback-named")

    m = RE_CALLBACK_UNDECIDED.search(desc)
    if m:
        cb = normalize_place(m.group(2))
        return ("callback_slot", f"callback:{m.group(1)}:{cb}", "callback-undecided")

    m = RE_CALLBACK_WITHDRAWN.search(desc)
    if m:
        return ("callback_slot", f"callback:{m.group(1)}", "callback-withdrawn")

    m = RE_CALLBACK_HANDOFF.search(desc)
    if m:
        return ("callback_slot", f"callback:{m.group(1)}", "callback-handoff-unbranched")

    m = RE_CALLBACK_RET_UNTESTED.search(desc)
    if m:
        return ("callback_slot", f"callback:{m.group(1)}", "callback-return-out-untested")

    # 2. global_symbol
    m = RE_STATIC_STORAGE_PUB.search(desc)
    if m:
        return ("global_symbol", m.group(1), "static-storage-publication")

    if RE_STATIC_THREAD_KEY.search(desc):
        return ("global_symbol", "<static-storage:thread-key-finaliser>", "static-thread-key")

    m = RE_VOLATILE_OBJ.search(desc)
    if m:
        return ("global_symbol", f"volatile:{m.group(1)}", "volatile-object")

    m = RE_RETENTION_IN.search(desc)
    if m:
        callee, target = m.group(1), normalize_place(m.group(3))
        if target == "global":
            return ("global_symbol", f"global:{callee}", "retention-in-global")
        if "->" in target or "." in target:
            return ("record_field_place", target, "retention-in-field")
        return (None, None, "retention-non-field")

    # 3. record_field_place
    m = RE_MEMBER_FORMAL.search(desc)
    if m:
        sub = "member-store-through-formal" if "custody-carrying" in desc else "member-release-through-formal"
        return ("record_field_place", normalize_place(m.group(1)), sub)

    m = RE_RETENTION_OVERWRITE.search(desc)
    if m:
        return ("record_field_place", normalize_place(m.group(2)), "retention-overwrite-field")

    m = RE_MEMBER_PATH_UNDECIDED.search(desc)
    if m:
        return ("record_field_place", normalize_place(m.group(2)), "member-path-undecided")

    m = RE_PUB_CONTAINER.search(desc)
    if m:
        place = normalize_place(m.group(2))
        if "->" in place or "." in place:
            return ("record_field_place", place, "publication-into-field-container")
        return (None, None, "publication-into-local-container")

    m = RE_PUB_UNNAMEABLE.search(desc)
    if m:
        place = normalize_place(m.group(2))
        if "->" in place or "." in place:
            return ("record_field_place", place, "publication-unnameable-field")
        return (None, None, "publication-unnameable-other")

    m = RE_UNLINK_MISMATCH.search(desc)
    if m:
        return ("record_field_place", f"{m.group(2)}.{m.group(4)}", "unlink-field-mismatch")

    m = RE_FRAME_INTERIOR_MOVE.search(desc)
    if m:
        place = normalize_place(m.group(1))
        if "->" in place or "." in place:
            return ("record_field_place", place, "frame-interior-field-move")
        return (None, None, "frame-interior-non-field")

    m = RE_DESCRIPTOR_CELL.search(desc)
    if m:
        return ("record_field_place", normalize_place(m.group(2)), "descriptor-cell-undecided")

    if RE_FIELD_LINK_ESCAPE.search(desc):
        return ("record_field_place", "<field-link-escape>", "field-link-escape")

    m = RE_LINKED_FIELDS_RELEASE.search(desc)
    if m:
        return ("record_field_place", f"{m.group(1)}.*", "linked-fields-release")

    m = RE_HOLDER_OUTLIVES.search(desc)
    if m:
        place = normalize_place(m.group(1))
        if "->" in place or "." in place:
            return ("record_field_place", place, "holder-outlives-field")
        return (None, None, "holder-outlives-local")

    # 4. external_callee (cross-unit calls only; same-unit uncontracted calls tracked separately)
    m = RE_UNCONTRACTED_CALL.search(desc)
    if m:
        callee = m.group(1)
        units = fn_units.get(callee, set())
        if caller_unit in units:
            return (None, None, "same-unit-uncontracted-callee")
        sub = "cross-unit-in-report" if units else "external-to-report"
        return ("external_callee", callee, sub)

    m = RE_WITHDRAWN_CALL.search(desc)
    if m:
        callee = m.group(1)
        units = fn_units.get(callee, set())
        if caller_unit in units:
            return (None, None, "same-unit-withdrawn-callee")
        sub = "withdrawn-cross-unit" if units else "withdrawn-external"
        return ("external_callee", callee, sub)

    m = RE_MEMBER_EFFECT_CALL.search(desc)
    if m:
        callee = m.group(1)
        units = fn_units.get(callee, set())
        if caller_unit in units:
            return (None, None, "same-unit-member-effect-call")
        return ("external_callee", callee, "member-effect-call-refused")

    m = RE_MEMBER_PATH_HELPER.search(desc)
    if m:
        callee = m.group(1)
        units = fn_units.get(callee, set())
        if caller_unit in units:
            return (None, None, "same-unit-member-path-helper")
        return ("external_callee", callee, "member-path-helper")

    return (None, None, "other")


def analyze_report(label: str, path: Path, top_n: int = 15) -> dict[str, Any]:
    st = path.stat()
    mtime_utc = datetime.fromtimestamp(st.st_mtime, tz=timezone.utc).strftime(
        "%Y-%m-%dT%H:%M:%SZ"
    )
    sha = file_sha256(path)

    with path.open("r", encoding="utf-8") as f:
        doc = json.load(f)

    invocation_path = path.parent / "resource-diagnostics.invocation.json"
    invocation: dict[str, Any] = {}
    if invocation_path.is_file():
        with invocation_path.open("r", encoding="utf-8") as f:
            inv = json.load(f)
        invocation = {
            "path": str(invocation_path),
            "source_revision": inv.get("source_revision"),
            "tool": inv.get("tool"),
            "selection_name": (inv.get("selection") or {}).get("name")
            if isinstance(inv.get("selection"), dict)
            else None,
            "monkey_linked": inv.get("monkey_linked"),
            "invocation_report_sha256": inv.get("report_sha256"),
        }

    functions: dict[str, dict[str, Any]] = doc.get("functions", {})
    fn_units: dict[str, set[str]] = defaultdict(set)
    for fn_entry in functions.values():
        fname = fn_entry.get("function")
        ulabel = fn_entry.get("unit_label")
        if isinstance(fname, str) and isinstance(ulabel, str):
            fn_units[fname].add(ulabel)

    verdict_counts: Counter[str] = Counter()
    total_unknown_diags = 0
    unknown_rows = 0
    unknown_zero_diag_rows = 0

    occ_by_kind: Counter[str] = Counter()
    sym_occ_by_kind: dict[str, Counter[str]] = {k: Counter() for k in KINDS}
    subkind_counts: dict[str, Counter[str]] = {k: Counter() for k in KINDS}
    non_crossing_counts: Counter[str] = Counter()

    solo_rows_by_kind: Counter[str] = Counter()
    solo_rows_by_symbol: dict[str, Counter[str]] = {k: Counter() for k in KINDS}
    kind_only_rows_by_kind: Counter[str] = Counter()
    rows_touching_kind: dict[str, int] = {k: 0 for k in KINDS}

    for fn_key, fn_entry in functions.items():
        verdict = fn_entry.get("verdict", "Unknown")
        verdict_counts[verdict] += 1
        if verdict != "Unknown":
            continue
        unknown_rows += 1
        caller_unit = fn_entry.get("unit_label", "")
        diags = fn_entry.get("diagnostics") or []
        if not diags:
            unknown_zero_diag_rows += 1
            continue

        row_pairs: set[tuple[str | None, str | None]] = set()
        row_kinds: set[str | None] = set()

        for diag in diags:
            total_unknown_diags += 1
            desc = diagnostic_text(diag)
            kind, sym, subkind = classify_diagnostic(desc, caller_unit, fn_units)
            row_pairs.add((kind, sym))
            row_kinds.add(kind)
            if kind is None:
                non_crossing_counts[subkind] += 1
            else:
                assert sym is not None
                occ_by_kind[kind] += 1
                sym_occ_by_kind[kind][sym] += 1
                subkind_counts[kind][subkind] += 1

        for k in KINDS:
            if k in row_kinds:
                rows_touching_kind[k] += 1

        if len(row_kinds) == 1:
            only_kind = next(iter(row_kinds))
            if only_kind is not None:
                kind_only_rows_by_kind[only_kind] += 1
                if len(row_pairs) == 1:
                    _, only_sym = next(iter(row_pairs))
                    assert only_sym is not None
                    solo_rows_by_kind[only_kind] += 1
                    solo_rows_by_symbol[only_kind][only_sym] += 1

    kind_summary: dict[str, Any] = {}
    for k in KINDS:
        top_solo = [
            {
                "symbol": sym,
                "solo_blocked_rows": cnt,
                "total_occurrences": sym_occ_by_kind[k][sym],
            }
            for sym, cnt in sorted(
                solo_rows_by_symbol[k].items(),
                key=lambda kv: (-kv[1], -sym_occ_by_kind[k][kv[0]], kv[0]),
            )[:top_n]
        ]
        top_occ = [
            {
                "symbol": sym,
                "total_occurrences": cnt,
                "solo_blocked_rows": solo_rows_by_symbol[k][sym],
            }
            for sym, cnt in sorted(
                sym_occ_by_kind[k].items(),
                key=lambda kv: (-kv[1], -solo_rows_by_symbol[k][kv[0]], kv[0]),
            )[:top_n]
        ]
        kind_summary[k] = {
            "occurrences": occ_by_kind[k],
            "distinct_symbols": len(sym_occ_by_kind[k]),
            "rows_touching_kind": rows_touching_kind[k],
            "kind_only_blocked_rows": kind_only_rows_by_kind[k],
            "solo_blocked_rows": solo_rows_by_kind[k],
            "distinct_solo_blocking_symbols": len(solo_rows_by_symbol[k]),
            "subkinds": dict(subkind_counts[k].most_common()),
            "top_solo_blockers": top_solo,
            "top_by_occurrences": top_occ,
        }

    return {
        "label": label,
        "report_path": str(path),
        "bytes": st.st_size,
        "mtime_utc": mtime_utc,
        "sha256": sha,
        "invocation": invocation,
        "unit_count": len(doc.get("units", [])),
        "function_count": len(functions),
        "verdict_counts": {
            "Safe": verdict_counts["Safe"],
            "Pending": verdict_counts["Pending"],
            "Unknown": verdict_counts["Unknown"],
            "Unsafe": verdict_counts["Unsafe"],
        },
        "unknown_rows": unknown_rows,
        "unknown_zero_diag_rows": unknown_zero_diag_rows,
        "total_unknown_diagnostics": total_unknown_diags,
        "classified_crossing_diagnostics": sum(occ_by_kind.values()),
        "non_crossing_diagnostics": dict(non_crossing_counts.most_common()),
        "kinds": kind_summary,
    }


def format_text_summary(results: list[dict[str, Any]]) -> str:
    lines: list[str] = []
    for r in results:
        vc = r["verdict_counts"]
        lines.append(f"=== {r['label']} ===")
        lines.append(f"  path: {r['report_path']}")
        lines.append(
            f"  bytes: {r['bytes']:,}  mtime_utc: {r['mtime_utc']}  sha256: {r['sha256'][:16]}..."
        )
        inv = r["invocation"]
        if inv:
            lines.append(
                f"  revision: {inv.get('source_revision')}  selection: {inv.get('selection_name') or 'full-current'}  monkey_linked: {inv.get('monkey_linked')}"
            )
        lines.append(
            f"  units: {r['unit_count']}  functions: {r['function_count']}  "
            f"(Safe {vc['Safe']} / Pending {vc['Pending']} / Unknown {vc['Unknown']} / Unsafe {vc['Unsafe']})"
        )
        lines.append(
            f"  Unknown diagnostics: {r['total_unknown_diagnostics']:,} "
            f"(crossing: {r['classified_crossing_diagnostics']:,}, "
            f"non-crossing: {r['total_unknown_diagnostics'] - r['classified_crossing_diagnostics']:,})"
        )
        lines.append(
            f"  {'kind':<20} {'occ':>8} {'distinct':>9} {'touch':>7} {'kind-only':>10} {'solo-rows':>10} {'solo-syms':>10}"
        )
        for k in KINDS:
            ks = r["kinds"][k]
            lines.append(
                f"  {k:<20} {ks['occurrences']:>8,} {ks['distinct_symbols']:>9,} "
                f"{ks['rows_touching_kind']:>7,} {ks['kind_only_blocked_rows']:>10,} "
                f"{ks['solo_blocked_rows']:>10,} {ks['distinct_solo_blocking_symbols']:>10,}"
            )
        for k in KINDS:
            ks = r["kinds"][k]
            lines.append(f"  -- Top solo-blockers ({k}):")
            if not ks["top_solo_blockers"]:
                lines.append("     (none)")
            for item in ks["top_solo_blockers"][:10]:
                lines.append(
                    f"     {item['solo_blocked_rows']:>5} solo ({item['total_occurrences']:>5} occ)  {item['symbol']}"
                )
        lines.append("")
    return "\n".join(lines)


def parse_report_arg(raw: str) -> tuple[str, Path]:
    if "=" in raw:
        label, path_str = raw.split("=", 1)
        return (label.strip(), Path(path_str))
    p = Path(raw)
    return (p.parent.parent.parent.name if len(p.parts) >= 4 else p.stem, p)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "reports",
        nargs="+",
        help="One or more `resource-diagnostics.json` paths, optionally prefixed with `label=`.",
    )
    parser.add_argument(
        "--top",
        type=int,
        default=15,
        help="Number of top solo-blocking and top-occurring symbols/places to keep per kind (default: 15).",
    )
    parser.add_argument(
        "--json-out",
        type=Path,
        default=None,
        help="Optional path to write full machine-readable JSON census output.",
    )
    args = parser.parse_args(argv)

    results: list[dict[str, Any]] = []
    for raw in args.reports:
        label, path = parse_report_arg(raw)
        if not path.is_file():
            print(f"error: report not found: {path}", file=sys.stderr)
            return 2
        results.append(analyze_report(label, path, top_n=args.top))

    if args.json_out is not None:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(
            json.dumps({"schema": "quirin-cross-module-pointer-census/1", "reports": results}, indent=2) + "\n",
            encoding="utf-8",
        )

    print(format_text_summary(results))
    return 0


if __name__ == "__main__":
    sys.exit(main())
