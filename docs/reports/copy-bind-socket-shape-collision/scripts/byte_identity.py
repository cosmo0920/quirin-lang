#!/usr/bin/env python3
"""byte_identity.py BASE_PROBE TIP_PROBE BASE_CLI TIP_CLI CENSUS OUT_JSON

Compare the library probe (`profile_probe.rs`: summary.tsv + c/) and the CLI
run (`cli_run.py`: cli.jsonl + emit/) of base and tip, byte for byte, and
write a compact summary with SHA-256 digests. Exit 1 if anything differs."""
import collections
import hashlib
import json
import pathlib
import sys


def tree(directory: pathlib.Path):
    digest = hashlib.sha256()
    count = 0
    for path in sorted(directory.rglob("*")):
        if path.is_file():
            count += 1
            digest.update(str(path.relative_to(directory)).encode() + b"\0")
            digest.update(hashlib.sha256(path.read_bytes()).digest())
    return {"files": count, "sha256": digest.hexdigest()}


def side(probe: pathlib.Path, cli: pathlib.Path):
    return {
        "library_summary_sha256": hashlib.sha256((probe / "summary.tsv").read_bytes()).hexdigest(),
        "library_c": tree(probe / "c"),
        "cli_jsonl_sha256": hashlib.sha256((cli / "cli.jsonl").read_bytes()).hexdigest(),
        "cli_emit": tree(cli / "emit"),
    }


def main() -> int:
    base_probe, tip_probe, base_cli, tip_cli, census, out = map(pathlib.Path, sys.argv[1:7])
    rows = [line.split("\t") for line in (tip_probe / "summary.tsv").read_text().splitlines()]
    by_file = {row[0]: row for row in rows}
    cli = [json.loads(line) for line in (tip_cli / "cli.jsonl").read_text().splitlines()]
    # Only the census's first section, the claimed `let NAME = NAME;` shape.
    section = census.read_text().split("\n\n")[1]
    hits = [line.strip().split(":")[0] for line in section.splitlines() if line.startswith("  ")]

    def verdict(path: str) -> str:
        row = by_file[path]
        return row[2] if row[1] == "OK" else "refused " + row[2].split('code: "')[1][:4]

    result = {
        "base": side(base_probe, base_cli),
        "tip": side(tip_probe, tip_cli),
        "files": len(rows),
        "library_status": dict(collections.Counter(row[1] for row in rows)),
        "admitted_profiles": dict(collections.Counter(row[2] for row in rows if row[1] == "OK")),
        "cli_check_exit0": sum(1 for row in cli if row["check"][0] == 0),
        "cli_emit_exit0": sum(1 for row in cli if row["emit"][0] == 0),
        "census_occurrence_files": {path: verdict(path) for path in sorted(set(hits))},
    }
    result["identical"] = result["base"] == result["tip"]
    out.write_text(json.dumps(result, indent=1, sort_keys=True) + "\n")
    print(json.dumps({k: result[k] for k in ("files", "library_status", "cli_check_exit0", "cli_emit_exit0", "identical")}))
    return 0 if result["identical"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
